# The .lconf format

A `.lconf` file says what's in a picture. Things written later are painted on top.

```lconf
canvas: 512, 512
origin: center

gold = #ffc531

circle coin {
  r: 200
  fill: linear(lighten(gold, 25%), gold, darken(gold, 20%))
  star { tips: 5; r: 100, 48; round: 12; fill: darken(gold, 30%) }
  bevel: 24
  shadow: 0, 20, 30, #00000080
}
```

- `key: value` is a setting. More values go after commas, also on the next line.
- `name = value` gives a value a name, to use anywhere below it. Change it once and everything follows.
- `kind name { ... }` is an object. The name is optional, but gives you a way to look at that part alone.
- Entries go on their own lines, or after a `;`. Comments start with `//`.
- Values are numbers (`12`, `-4.5`, `50%`), colors (`#rgb`, `#rrggbb`, `#rrggbbaa`), text (`"hi"`), and points (`(10, 20)`).

## Places and angles

x goes right and y goes down. Inside of an object, `0, 0` is that object's own center. Moving, turning or scaling an object takes everything in it along.

Angles are in degrees: 0 is right, 90 is down, 180 is left and -90 is up. `rotate` turns clockwise.

## The whole picture

| Setting | What it does |
| --- | --- |
| `canvas: 1024, 1024` | The size |
| `origin: center` | Puts `0, 0` in the middle. Otherwise it's `top_left` |
| `background: #14213d` | Any paint. Without it, the background is clear |
| `export: "icon.png", 512` | A file to write, and its width. Can be there more than once |

## Shapes

| Shape | Its settings |
| --- | --- |
| `circle` | `r: 50`, or `r: 50, 30` for an ellipse |
| `rect` | `size: 200, 100`, `radius: 20` or one for each corner from the top left, clockwise |
| `ngon` | `sides: 6`, `r: 50`, `round: 8` |
| `star` | `tips: 5`, `r: 50, 25` (outer, inner), `round: 4` |
| `ring` | `r: 50, 35` (outer, inner) |
| `arc` | `r: 50`, `angles: 180, 360`. A line, so give it a `stroke` |
| `pie` | `r: 50`, `angles: -90, 30` |
| `line` | `points: (0, 0), (50, 20)` |
| `curve` | `points: ...`, a smooth line through all of them |
| `brush` | `points: ...`, `width: 2, 20, 4`. A smooth line that gets thicker and thinner |
| `poly` | `points: ...`, `round: 10`. Straight sides |
| `blob` | `points: ...`, a smooth closed shape through all of them |
| `path` | `d: "M0 0 L50 0 Z"`, as in SVG |
| `text` | `text: "HI"`, `size`, `font: "Name"`, `weight: 100` to `900`, `italic: true`, `spacing`, `line_height`, `align: left` |
| `image` | `file: "photo.png"`, `size: 200, 100` |
| `sprite` | `rows`, `colors`, `pixel: 16`. See Pixel art |

Shapes sit around their center. Those made of `points` or a `path` are where their points say.

A shape without a `fill` or `stroke` is gray, so you can block out a picture before coloring it.

### Things in a shape

Objects in a shape are painted onto it, and never past its edge. That's how to add shading, shine and patterns:

```lconf
circle ball {
  at: 512, 512
  r: 200
  fill: #ff4d6d
  circle shade { at: 60, 80; r: 260; fill: radial(#00000000, (#00000000, 60%), #00000090) }
  circle shine { at: -70, -90; r: 60, 36; rotate: -35; fill: #ffffffc0; blur: 14 }
}
```

What's painted onto a see-through shape is just as see-through. So for a glass bottle, draw the liquid first, and the glass over it.

## Groups

| Group | What it does |
| --- | --- |
| `group` | Holds objects together. `layer` is the same |
| `inside` | Paints only onto what's already in the group |
| `cut` | Takes away from what's already in the group |
| `mask` | Keeps only what's under it, in the whole group |

With a `fill`, a group becomes one single shape: its objects only give the outline. `inside` still paints on top.

```lconf
group moon {
  at: 512, 512
  fill: linear(#fff6d0, #ffd257)
  circle { r: 200 }
  cut { circle { r: 170; at: 90, -50 } }
  inside { circle { r: 24; at: -120, 60; fill: #e0a83c } }
  glow: 60, #ffd25780
}
```

## Settings of every object

| Setting | What it does |
| --- | --- |
| `at: 10, 20` | Where its center goes |
| `rotate: 45` | Turns it |
| `scale: 1.5` or `scale: 1, 0.5` | Makes it larger or flatter, with its effects |
| `skew: 10, 0` | Leans it, in degrees |
| `mirror: x` | Adds a flipped copy on the other side of `0, 0`: `x` left and right, `y` up and down, or `both` |
| `repeat: 8, rotate=45` | That many copies, each turned, moved (`x=`, `y=`) or scaled (`scale=`) further than the last |
| `fill: #f00` | A paint, or more on top of each other. `none` for nothing |
| `stroke: #000, 8` | A line along the edge. Also `side=inside` or `outside`, `cap=round`, `flat` or `square`, `join=round`, `sharp` or `bevel`, `dash=(20, 10)` |
| `opacity: 50%` | See-through |
| `blend: multiply` | `normal`, `multiply`, `screen`, `overlay`, `add`, `soft_light`, `hard_light`, `darken`, `lighten`, `dodge`, `burn`, `difference` |
| `hidden: true` | Leaves it out |

`mirror` and `repeat` go around the `0, 0` of whatever the object is in. So draw one eye or one petal away from the center, and let them add the rest:

```lconf
origin: center
group flower {
  blob { at: 0, -150; points: (0, 120), (-70, 0), (0, -110), (70, 0); fill: linear(#ff9ecb, #e8488a); repeat: 8, rotate=45 }
  circle { r: 70; fill: #ffd257 }
}
```

A blend only sees what's in the same group or shape.

## Paints

| Paint | Example |
| --- | --- |
| A color | `#ff4d6d` |
| Across, top to bottom unless there's an `angle` | `linear(#fff, #f00, #800, angle=45)` |
| From a point outwards. `at` goes from -1 to 1 across the shape | `radial(#fff, #f00, at=(-0.3, -0.4), r=1.2)` |
| Around a point | `conic(#f00, #0f0, #f00, angle=-90)` |
| Clouds, wood, dirt. `size` can be flat, like wood grain | `noise(#0004, #0000, size=(160, 9), detail=3, contrast=2, seed=1)` |
| Stripes | `stripes(#fff2, #0000, width=20, angle=45)` |
| Dots | `dots(#fff4, #0000, r=6, gap=24)` |
| Checkers | `checker(#fff, #ccc, size=20)` |
| A picture, stretched over the shape | `image("photo.png")` |

A gradient's colors are spread evenly. To place one, write it as `(#fff, 30%)`.

To change a color: `lighten(c, 20%)`, `darken(c, 20%)`, `saturate(c, 20%)` (or `-20%`), `hue(c, 30)`, `alpha(c, 50%)`, `mix(a, b, 50%)`. To make one: `rgb(255, 80, 0)`, `hsl(200, 80%, 50%)`.

## Effects

They work on the object with everything in it, one after another in the order they're written. So an `outline` before a `shadow` gets a shadow too.

| Effect | Values, with what they are when left out |
| --- | --- |
| `shadow` | `x=0, y=12, blur=24, color=#00000073` |
| `inner_shadow` | `x=0, y=12, blur=24, color=#00000073` |
| `glow` | `size=30, color=#fff, strength=1` |
| `inner_glow` | `size=30, color=#fff, strength=1` |
| `outline` | `width=8, color=#000` (any paint). Around everything, like a sticker's edge |
| `bevel` | `size=20, strength=60%, angle=-120, soften=30%, light=#fff, shade=#000`. Rounds the edges and lights them. `angle` is where the light comes from |
| `extrude` | `x=0, y=20, color=#000, to=...`. Gives it a side, for thick text and buttons |
| `blur` | `size=10` |
| `grain` | `amount=10%, size=1, seed=1` |
| `roughen` | `amount=6, size=40, seed=1`. Makes edges uneven, as if drawn by hand |
| `pixelate` | `size=8` |
| `tint` | `color, amount=100%` |
| `adjust` | `brightness=0%, contrast=0%, saturation=0%, hue=0` |

Values can go in order (`shadow: 0, 20, 30, #0008`) or by name (`shadow: y=20, color=#0008`). Shadows and light keep their direction when an object is turned.

## Your own objects

`object` describes something once, to use it as often as you like. Names in it are its own values, which each use can replace:

```lconf
object gem {
  color = #ff4d6d
  poly { points: (-34, -30), (34, -30), (56, -2), (0, 52), (-56, -2); round: 5; fill: linear(lighten(color, 25%), darken(color, 30%)) }
}

gem ruby { at: 300, 300 }
gem emerald { color = #4be38a; at: 500, 300; scale: 2 }
```

`use "gems.lconf"` brings in the objects and names of another file in the same folder, or below it.

## Pixel art

Each letter is a pixel. `.` is clear.

```lconf
sprite heart {
  at: 512, 512
  pixel: 32
  colors: r=#ff4d6d, w=#ffffff
  rows: ".rr.rr.",
        "rwrrrrr",
        "rrrrrrr",
        ".rrrrr.",
        "..rrr..",
        "...r..."
}
```
