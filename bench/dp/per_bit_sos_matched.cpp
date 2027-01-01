#include <algorithm>
#include <iostream>
#include <utility>
#include <vector>

using namespace std;
using ll = long long;
using Pairs = vector<pair<int, int>>;

void sos_sup(vector<ll>& a) {
    int n = static_cast<int>(a.size());
    for (int bit = 1; bit < n; bit <<= 1)
        for (int mask = 0; mask < n; ++mask)
            if ((mask & bit) == 0)
                a[mask] += a[mask | bit];
}

ll fast(int k, Pairs arr) {
    int n = static_cast<int>(arr.size());
    int full = (1 << k) - 1;

    for (auto& [a, b] : arr) {
        int both = a & b;
        if (both == a || both == b)
            a = b = both;
    }

    vector<vector<ll>> cnt(k);
    for (int i = 0; i < k; ++i) {
        auto& narr = cnt[i];
        narr.assign(1 << k, 0);
        for (auto [a, b] : arr) {
            if (a & (1 << i))
                ++narr[full ^ a];
            if (b & (1 << i))
                ++narr[full ^ b];
            if ((a & (1 << i)) || (b & (1 << i)))
                --narr[(full ^ a) & (full ^ b)];
        }
        sos_sup(narr);
    }

    vector<ll> dp(1 << k, 0);
    for (int x = 1; x <= full; ++x) {
        ll ans = 0;
        for (int i = 0; i < k; ++i) {
            if (!(x & (1 << i))) continue;
            int nxt = x ^ (1 << i);
            ans = max(ans, cnt[i][nxt] * (__builtin_popcount(x) - 1) + dp[nxt]);
        }
        dp[x] = ans;
    }

    ll empty = count_if(arr.begin(), arr.end(), [](auto p) { return p.first == 0; });
    ll ans = dp[full] + empty * k;
    return 1LL * n * k - ans;
}

int main() {
    ios::sync_with_stdio(false);
    cin.tie(nullptr);

    int t;
    if (!(cin >> t)) return 0;
    while (t--) {
        int n, k;
        cin >> n >> k;
        Pairs arr(n);
        for (auto& p : arr) cin >> p.first;
        for (auto& p : arr) cin >> p.second;
        cout << fast(k, arr) << '\n';
    }
}
