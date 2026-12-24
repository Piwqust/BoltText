---
title: Everything at once
author: Letterpin
tags: [example, markup]
---

<p align="center">
  <img src="pictures/lighthouse.svg" width="260" alt="A lighthouse at dusk">
</p>

<h1 align="center">Everything at once</h1>

<p align="center">
  All that Letterpin can show, on a single page.<br>
  <img src="pictures/badge-status.svg" alt="status: third draft"> <img src="pictures/badge-reading.svg" alt="reading: 4 minutes">
</p>

[TOC]

## Text

A word can be **bold**, *italic*, ~~struck out~~, <u>underlined</u> or `in code`. A thought can be ==marked==, and keys look like this: <kbd>Ctrl</kbd> + <kbd>S</kbd>. There is colour as well: <span style="color: #2e8a63">green</span> and <span style="background: #cfe3ff; color: #14365f">on blue</span>.

Water is H<sub>2</sub>O, and floors are measured in m<sup>2</sup>. <small>Small letters are for the small print.</small> &copy; 2026

<!-- Only those who open the source will see this remark. -->

## Formulas ##

The most beautiful equation is $e^{i\pi} + 1 = 0$. A fraction like $\frac{a+b}{2}$ sits in the line among the words, and so does a root: $\sqrt{x^2 + y^2}$.

$$
\int_{-\infty}^{\infty} e^{-x^2}\,dx = \sqrt{\pi}
$$

$$
|x| = \begin{cases}
  x, & \text{if } x \ge 0 \\
  -x, & \text{if } x < 0
\end{cases}
$$

| Shape | Area | Perimeter |
| :--- | :---: | ---: |
| Circle | $\pi r^2$ | $2\pi r$ |
| Square | $a^2$ | $4a$ |
| Triangle | $\frac{1}{2}ah$ | $a + b + c$ |

## Diagrams

```mermaid
flowchart LR
  Idea --> Draft --> Edits
  Edits -->|once more| Draft
  Edits --> Text
```

```mermaid
sequenceDiagram
  Editor->>Author: Is it done?
  Author-->>Editor: Almost
  Note over Editor,Author: A week goes by
  Editor->>Author: And now?
  Author-->>Editor: One more comma
```

```vega-lite
{
  "title": "Words written",
  "data": {"values": [
    {"day": "Mon", "words": 420}, {"day": "Tue", "words": 610}, {"day": "Wed", "words": 180},
    {"day": "Thu", "words": 540}, {"day": "Fri", "words": 730}
  ]},
  "mark": "bar",
  "encoding": {
    "x": {"field": "day", "type": "nominal", "sort": null, "title": null},
    "y": {"field": "words", "type": "quantitative", "title": null}
  }
}
```

## Lists

- Bread
- Cheese:
  - hard
  - soft
- Tea

1. Warm the pot

2. Wait for five minutes

- [x] Buy the tickets
- [ ] Pack the suitcase

## Quotes and notes

> Brevity is the soul of wit.
> — *William Shakespeare*

> [!NOTE]
> A note says what is good to know.

> [!WARNING]
> And a warning keeps you out of trouble.

## Code

```python
def greeting(name: str) -> str:
    """Says hello the way people do."""
    return f"Good morning, {name}!"
```

---

Every thought has a source[^play], and some have two[^after].

[^play]: *Hamlet*, act 2, scene 2.
[^after]: The same place. The man who says it then goes on talking for quite a while.
