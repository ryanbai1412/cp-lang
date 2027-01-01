#include <iostream>
#include <vector>
using namespace std;

int main() {
    ios::sync_with_stdio(false);
    cin.tie(nullptr);
    int n;
    cin >> n;
    vector<long long> a(n * n);
    for (auto& x : a) cin >> x;
    long long sum = 0;
    for (int rep = 0; rep < 20; ++rep)
        for (int r = 0; r < n; ++r)
            for (int c = 0; c < n; ++c)
                sum += (r + 1) * a[r * n + c] % (c + 7);
    cout << sum << '\n';
}
