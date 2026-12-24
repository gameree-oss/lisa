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
| `image` | `file: "photo.png"`, `size: 200, 100`, `cutout: 10%`. See Images |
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
| A picture. Fills the shape, and leaves out what's too much | `image("photo.png")` |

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

## Images

PNG, JPG, WebP and GIF files can be used from the same folder, or below it. `lisa paste photo.png` saves the picture that's on the clipboard.

- `image { file: "photo.png"; size: 400 }` keeps its proportions. With two numbers it's cropped to fit.
- `cutout: 10%` clears a plain background, starting from the edges. A higher number clears more colors.
- `circle { r: 200; fill: image("photo.png") }` crops it into a shape. `image("photo.png", 10%)` also cuts it out.

## 3D models

A `model` holds solid things. Lisa lights them and works out the shadows and reflections. For everything around it, a model is a flat object like any other, so it can have an `outline`, a `glow` or something in front of it.

```lconf
origin: center
model potion {
  size: 700, 900
  view: 25, 12
  floor: shadow
  lathe glass { points: (0, 0), (50, 0), (66, 40), (50, 84), (20, 100), (20, 130), (0, 130); round: 14; color: #cfe4ff; material: glass }
  lathe liquid { points: (0, 5), (46, 5), (60, 40), (56, 62), (0, 62); round: 10; color: #ff3d68; shine: 70% }
  cylinder cork { at: 0, 138; r: 18, 22; height: 26; round: 4; color: #c98a4e; material: wood }
}
```

In a model, x goes right, **y goes up** and z comes towards the viewer. It's scaled to fill its `size`, so any units work.

| Setting of the model | What it does |
| --- | --- |
| `size: 900` or `size: 900, 700` | The space it fills |
| `view: 30, 18` | How far the camera goes around to the right, and up. Or `front`, `left` (their left side, also `side`), `right`, `back`, `top`, `iso`, `hero` |
| `lens: 25` | How wide the lens is. 0 has no perspective |
| `light: -40, 50, #fff7eb` | Where the light comes from: around, seen from the camera, and up. And its color |
| `rim: #bfd9ff` | The color of the light from behind, or `none` |
| `style: toon` | Flat colors with one hard shade and lines, like a cartoon |
| `ink: 8, #2a1013` | Lines around every part, how wide and in which color, or `none`. Also without `toon` |
| `unit: 4` | Pixels for one unit, instead of filling the `size`. 0, 0, 0 goes where the model is, and `ink` is in units too. For models that have to be equally large |
| `floor: shadow` | Catches the shadow. A number after it isn't needed, but `floor: -20` puts it at a height |

| Solid | Its settings |
| --- | --- |
| `ball` | `r: 30`, or `r: 30, 20, 25` |
| `box` | `size: 60, 40, 30`, `round: 5` |
| `cylinder` | `r: 20` or `r: 20, 10` (bottom, top), `height: 50`, `round: 3` |
| `donut` | `r: 40, 6` (to the middle of the tube, and the tube). Faces the front |
| `limb` | `points: (0, 0, 0), (20, 30, 5)`, `width: 20, 8`. A smooth tube |
| `slab` | `depth: 12`, `round: 3`. Gives the flat objects in it a thickness. They have y going down, as always |
| `lathe` | `points: (0, 0), (40, 0), (30, 80)`, `round: 6`. An outline from the middle outwards, spun around the y axis |

A `group` holds solids together. `smooth: 12` melts them into each other, and a `cut` in it takes away from the others. A `cut` with a `color` paints the inside.

| Setting of solids and groups | What it does |
| --- | --- |
| `at: 10, 20, 5` | Where it goes |
| `rotate: 90, 0, 0` or `rotate: z=20` | Turns it around x, then y, then z, against the clock when the axis points at you |
| `scale: 1.5` | One number |
| `mirror: x` | Adds a flipped copy. Also `y` and `z` |
| `repeat: 8, rotate=45` | Copies around the y axis, or moved with `x=`, `y=`, `z=`, or with `scale=` |
| `color: #f00` | A color, or a paint seen from the front |
| `material: metal` | `plastic`, `matte`, `skin`, `metal`, `stone`, `wood`, `cloth`, `glass`, or `light`, which glows |
| `shine: 80%` | From dull to polished |

Colors and materials of a group are for everything in it that has none of its own.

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
