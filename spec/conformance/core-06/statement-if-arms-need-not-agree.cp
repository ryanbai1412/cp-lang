// expect: ok, output "put\nput\nok"
// rule: 01.6.5
// A statement `if` gives no value, so its arms need not agree in a unit fn.
fn put() = print("put")
fn drop() -> Bool = true
fn set(on: Bool):
    if on: put() else: drop()
fn twice(on: Bool):
    if on: drop() else: put()
    print("ok")
set(true)
set(false)
twice(false)
