This is my poor attempt to make a macro that for simple uses of iterators expands them out to what they would approximately be expanded into.

The macro takes in expressions that start with something iterable (can be a whole expression that returns an iterator though), then a zero or more iterator methods, and finally something that will consume the iterator.

Supported iteratables (called sources):
I tried to make it take in anything as an iterable

Supported iterator methods (non-consuming):
map
filter_map
filter
take
skip
enumerate
flat_map
chain
flatten
copied
cloned

Supported iterator consumers:
collect
fold
for_each
count
sum
any
all
find

Many of these operations take in functions as inputs. For those functions I support three things: 
the identifier to the function, 
the expression of the closure (though it currently cannot be move),
and macro idenitfiers by adding the custom #[mac] attribute in front of the identifier (in order to support expantion of outside pure functions during expantion)



WARNING: this macro expects relatively well formed code as input (so compile it to check for syntax and other errors first)
