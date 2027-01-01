// expect: ok, output "a YES YES ab"
// `Char` is a domain of 128 chars: `Char.try_nth(i)` is the char numbered `i`, `None` outside `0..Char.count`, in a generic body too.
fn letters<A: Domain>(idx: List<Int>) -> List<A> = [A.try_nth(i)! for i in idx]
print(Char.try_nth(97)!, yes(Char.try_nth(128) == None), yes(Char.try_nth(-1) == None), Str(letters<Char>([97, 98])))
