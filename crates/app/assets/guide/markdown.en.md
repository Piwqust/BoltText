# Markdown in one page

Put the caret into any paragraph to see how it is written.

## Text

**Bold**, *italic*, ~~struck through~~, ==marked==, `code`, <u>underlined</u>, x<sup>2</sup>, H<sub>2</sub>O and [a link](https://example.com).

An empty line begins a new paragraph. Two spaces at the end of a line  
break the line inside a paragraph.

## Headings

One to six `#` at the beginning of a line:

### Third level
#### Fourth level

## Lists

- an item
- another one
  - an inner one, moved with Tab

1. first
2. second

- [x] done
- [ ] still to do

## Quotes and notes

> A quote begins with the sign for "greater".

> [!NOTE]
> A note at the margin. There are TIP, IMPORTANT, WARNING and CAUTION too.

## Code

```python
def hello(name):
    return f"Hello, {name}!"
```

## Table

| Left | Centre | Right |
| :--- | :---: | ---: |
| tea | hot | 1.20 |
| coffee | very hot | 1.80 |

## Formulas

In a line: $e^{i\pi} + 1 = 0$. On its own:

$$
\int_0^\infty e^{-x^2}\,dx = \frac{\sqrt{\pi}}{2}
$$

## Diagrams

```mermaid
flowchart LR
    A[Idea] --> B{Good?}
    B -->|yes| C[Write it down]
    B -->|no| A
```

## Pictures, footnotes, a line

A picture is written `![caption](path/to/file.png)`.

A footnote stands where it is needed[^1].

---

[^1]: And its text anywhere, even at the very end.
