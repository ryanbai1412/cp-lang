// Match the port's sort followed by a scan of equal runs. The accepted
// submission counts with an ordered map instead.
#include <algorithm>
#include <iostream>
#include <vector>

int main() {
    std::ios::sync_with_stdio(false);
    std::cin.tie(nullptr);
    int n;
    std::cin >> n;
    std::vector<int> values(n);
    for (int& value : values) std::cin >> value;
    std::sort(values.begin(), values.end());
    for (int i = 0; i < n;) {
        int j = i + 1;
        while (j < n && values[j] == values[i]) ++j;
        std::cout << values[i] << ' ' << j - i << '\n';
        i = j;
    }
}
