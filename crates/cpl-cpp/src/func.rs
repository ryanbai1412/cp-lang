//! One fn's C++: its signature, then the locals its body names, then the body. The body is
//! printed first so a local or `cpl_ret` the body never names is never declared.
use super::*;
use cpl_ir::run::Stack;

impl<'a> Emit<'a> {
    pub(crate) fn func(&self, i: usize, f: &'a Func<CTy>, stack: &Stack) -> String {
        self.enter(f);
        let tail = self.tail[i];
        let region = f.region.is_some() && !tail;
        let ctx = Ctx {
            inner: Inner::None,
            in_lambda: false,
            fn_region: region,
        };
        let (mut body, mut label) = (String::new(), 0);
        // A lender in `tail` returns the cell its last statement lends.
        let n = f.body.len() - usize::from(tail);
        self.block(&f.body[..n], 1, &mut body, &mut label, ctx);
        // A plain fn whose last statement returns has no end to fall off.
        let returned = !tail && !region && matches!(f.body.last(), Some(Stmt::Return(_)));
        if let (true, Some(Stmt::LendOut(p))) = (tail, f.body.last()) {
            put_line!(body, "    return {};", self.place(p));
        } else if region {
            put_line!(body, "    return cpl_code;");
        } else if returned {
        } else if f.ret == CTy::Unit {
            put_line!(body, "    return cpl_unit{{}};");
        } else {
            put_line!(body, "    __builtin_unreachable();");
        }
        let named = glue::words(&body);
        let mut s = String::new();
        put_line!(s, "// {}", f.name);
        put_line!(s, "{} {{", self.sig(i, f, !stack.checked(i)));
        if let Some(guard) = values::frame_guard(stack, i) {
            put_line!(s, "{guard}");
        }
        s += &values::local_decls(self, f, &named);
        if region {
            put_line!(s, "    int cpl_code = 0;");
        } else if !tail && named.contains("cpl_ret") {
            put_line!(s, "    {} cpl_ret{{}};", self.names[&f.ret]);
        }
        s += &values::releases(f, &named);
        s + &body + "}\n"
    }
}
