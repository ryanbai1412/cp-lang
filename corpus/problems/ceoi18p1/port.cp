// Source: CEOI 2018 Day 1 (Cloud Computing), https://dmoj.ca/problem/ceoi18p1
// limits: 1400 ms, 256 MB
// Problem: n <= 2000 machines (cores <= 50, clock rate, price) and m <= 2000 orders (cores
//   <= 50, minimum rate, payment), rates and prices <= 1e9. An order's cores must all come
//   from machines bought with rate >= its minimum. Print the most payments minus costs.
// Solution: sweep all deals from the fastest rate down, machines before orders at equal
//   rate, so every machine an order may use is already in the pool. 0/1 knapsack on spare
//   cores (best[c], up to 50 n): a machine adds cores for its price, an order spends cores
//   for its payment; print the best entry. O((n + m) * 50 n).
// Bounds: n, m: 1..=2000; machines.cores, orders.cores: 1..=50; machines.rate, machines.price, orders.rate, orders.price: 1..=1e9
type Offer = (cores: 1..=50, rate: 1..=1e9, price: 1..=1e9)
let n: 1..=2000 = read()
let machines: [0..n]Offer = read()
let m: 1..=2000 = read()
let orders: [0..m]Offer = read()

// (rate, cores, gain); fastest first, at equal rate machines (positive cores) before orders
var deals = [
    (o.rate, o.cores, -o.price) for o in machines
] + [(o.rate, -o.cores, o.price) for o in orders]
deals.sort()

let top = 50 * n
var best: [0..=top]?Int = None  // best profit leaving this many spare cores
best[0] = 0
for (_, cores, gain) in deals.rev:
    // each deal is taken at most once: walk away from where the cores come from
    if cores > 0:
        for c in (cores..=top).rev: best[c] max= best[c - cores] + gain
    else:
        for c in 0..=top + cores: best[c] max= best[c - cores] + gain
var profit = 0
for b in best:
    if let v = b: profit max= v
print(profit)
