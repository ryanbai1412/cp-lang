#include <iostream>
#include <vector>

int main() {
    int n;
    std::cin >> n;
    std::vector<long long> a(n, 1);
    for (int i = 1; i < n; ++i) a[i] += a[i - 1];
    std::cout << a.back() << '\n';
}
