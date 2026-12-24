# lisa

Lets Claude Code draw. Pictures are config files, so any part of them can be changed later.

![A treasure chest full of coins and gems, drawn from examples/chest.lconf](docs/chest.png)

Claude writes a `.lconf` file, looks at the picture, and fixes what's off. It's good at icons, logos, game UI, sprites and stylized illustrations. It doesn't make photos.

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

Objects can hold others, with gradients, textures, masks, blending and effects. [The format](docs/lconf.md) has all of it, and [examples](examples) has pictures to start from.

## Install

You need [Rust](https://rustup.rs) and [Claude Code](https://claude.com/claude-code).

```sh
git clone https://github.com/gameree-oss/lisa
cargo install --path lisa
claude --plugin-dir lisa
```

Then ask for a picture, like "draw an icon of a health potion".

## By hand

```sh
lisa look chest.lconf      # Draw it, and print where the picture is
lisa export chest.lconf    # Write the PNG
lisa parts chest.lconf     # List the named parts
lisa help                  # Everything else
```

## License

[GPL-3.0](LICENSE)
