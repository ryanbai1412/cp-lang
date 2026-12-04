fn twice(xs: List<Int>) -> List<Int>:
    return xs.map(|x| x * 2).collect()  // <- here
print(twice([1, 2]))
