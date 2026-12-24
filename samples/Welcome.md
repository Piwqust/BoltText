# Welcome to Letterpin

This is an ordinary **Markdown** file. The marks show up only where the cursor is: put it into *this word* or into `this code`, and you will see how they are written.

![A lighthouse at dusk](pictures/lighthouse.svg)

## Things to try

Write the way you would on paper: ~~cross things out~~, add [links](https://github.com/marktext/marktext), paste a picture from the clipboard. An address like https://www.rust-lang.org becomes a link by itself, and `:tada:` turns into :tada:.

- Enter goes on with the list
- Items can hold more items:
  - a second level
    - and a third
- Tab moves an item to the right

1. The numbers
2. count themselves

### Tasks

- [x] Open a file in any encoding
- [x] Save it without spoiling it
- [ ] Write something good

> The present letter is a very long one, simply because I had no leisure to make it shorter.
> — *Blaise Pascal*

> [!TIP]
> Press **Ctrl+Shift+P**: every command is there, so you need not remember any.

## Code

```rust
/// Greets everyone in turn.
fn main() {
    let names = ["world", "Letterpin", "Rust"];
    for (n, name) in names.iter().enumerate() {
        println!("{}. Hello, {name}!", n + 1);
    }
}
```

## Tables

| File | Size | Opens |
| :--- | ---: | :---: |
| A note | 4 KB | at once |
| **A server log** | 480 MB | in about a second |
| `package-lock.json` | 2 MB | at once |

Formulas stand right in the line: $e^{i\pi} + 1 = 0$. The rest is in the file next to this one, [Everything at once](<Everything at once.md>).

---

There are footnotes too[^1].

[^1]: Like this one.
