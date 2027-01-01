//! Instrument only a readable release translation unit, never timed builds.
//! Charge raw buffers to the active trap location. A library operation may
//! inherit its caller's line. Line zero means no location is available.
use super::cxx;
use std::path::PathBuf;

pub fn build(cpp: &str) -> Result<PathBuf, String> {
    let allocation = "new T[k]";
    let clone = "cpl_clone(const cpl_raw<T>& r) {";
    // Two alternatives for fresh cells (plain or cleared), one for fully overwritten cells.
    if cpp.matches(allocation).count() != 3 || cpp.matches(clone).count() != 1 {
        return Err("expected the raw storage runtime from --release --cpp".into());
    }
    let line = if cpp.lines().any(|s| s.trim() == "static int cpl_at;") {
        "cpl_at"
    } else {
        "0"
    };
    let cpp = cpp
        .replace(
            allocation,
            "new T[(storage_cost().allocate(k * sizeof(T)), k)]",
        )
        .replace(
            clone,
            &format!("{clone} storage_cost().copy(r.n * sizeof(T));"),
        );
    let instrumented = format!(
        r#"#include <vector>
struct Cost {{
    unsigned long long allocated = 0, copied = 0, allocations = 0, clones = 0;
    void allocate(unsigned long long bytes) {{ allocated += bytes; ++allocations; }}
    void copy(unsigned long long bytes) {{ copied += bytes; ++clones; }}
}};
static std::vector<Cost> costs;
static Cost& storage_cost();
{cpp}
static Cost& storage_cost() {{
    const unsigned line = {line};
    if (costs.size() <= line) costs.resize(line + 1);
    return costs[line];
}}
struct Report {{
    ~Report() {{
        std::fprintf(stderr, "line allocated_bytes copied_bytes allocations clones\n");
        for (unsigned i = 0; i < costs.size(); ++i) {{
            const auto& c = costs[i];
            if (c.allocations || c.clones)
                std::fprintf(stderr, "%u %llu %llu %llu %llu\n", i,
                             c.allocated, c.copied, c.allocations, c.clones);
        }}
        // A planted clone must register at both sites.
        storage_cost() = {{}};
        cpl_raw<int64_t> a(17);
        auto b = cpl_clone(a);
        const auto& probe = storage_cost();
        if (probe.allocated != 34 * sizeof(int64_t) || probe.allocations != 2 ||
            probe.copied != 17 * sizeof(int64_t) || probe.clones != 1)
            std::abort();
        cpl_drop(b);
        cpl_drop(a);
    }}
}} report;
"#
    );
    cxx::build(
        instrumented.as_bytes(),
        &["-std=c++17", "-O2", "-pthread", "-x", "c++"],
    )
    .map(|(bin, _)| bin)
}
