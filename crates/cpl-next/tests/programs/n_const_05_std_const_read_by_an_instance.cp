// expect: ok, output "down-right\n9223372036854775807\n3.1415926536"
// rule: R01.6.1
// A std `const` read only by a body link asks for (`Dir8`'s `show` reads `DIR_NAMES`) is
// still set before main, as are the std consts main reads itself.
use std.grid.{Dir8}
use std.geometry.{PI}
print("{Dir8.all()[3]}")
print(inf)
print(PI)
