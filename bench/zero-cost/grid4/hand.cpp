#include <algorithm>
#include <climits>
#include <iostream>
#include <vector>
using namespace std;

int main() {
    ios::sync_with_stdio(false);
    cin.tie(nullptr);
    int n, m;
    cin >> n >> m;
    vector<vector<long long>> pre(n + 1, vector<long long>(m + 1));
    for (int i = 1; i <= n; ++i) {
        for (int j = 1; j <= m; ++j) {
            cin >> pre[i][j];
            pre[i][j] += pre[i-1][j] + pre[i][j-1] - pre[i-1][j-1];
        }
    }
    vector<long long> pay(n * n * m * m);
    auto at = [&](int a, int b, int c, int d) -> long long& {
        return pay[((a * n + b) * m + c) * m + d];
    };
    for (int a = n - 1; a >= 0; --a)
        for (int b = a; b < n; ++b)
            for (int c = m - 1; c >= 0; --c)
                for (int d = c; d < m; ++d) {
                    if (a == b && c == d) continue;
                    long long best = LLONG_MAX;
                    for (int r = a; r < b; ++r)
                        best = min(best, at(a, r, c, d) + at(r+1, b, c, d));
                    for (int k = c; k < d; ++k)
                        best = min(best, at(a, b, c, k) + at(a, b, k+1, d));
                    at(a, b, c, d) = best + pre[b+1][d+1] - pre[a][d+1]
                                       - pre[b+1][c] + pre[a][c];
                }
    cout << at(0, n-1, 0, m-1) << '\n';
}
