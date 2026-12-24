# lisa

Lets Claude Code draw. Pictures are config files, so any part of them can be changed later.

![A goblin king with an axe, drawn from examples/goblin.lconf](docs/goblin.png)

Claude writes a `.lconf` file, looks at the picture, and fixes what's off. It draws 3D renders, icons, logos, game UI, sprites and illustrations, and can use your own images in them. It doesn't make photos.

```lconf
canvas: 512, 512
origin: center

model coin {
  size: 440
  view: 35, 15
  floor: shadow
  group { color: #ffc531; material: metal
    cylinder { rotate: 90; r: 50; height: 12; round: 3 }
    donut { at: 0, 0, 6; r: 44, 4 }
    slab { at: 0, 0, 7; depth: 6; round: 2; star { r: 28, 13; round: 3 } }
  }
}
```

There's no 3D software involved. Lisa works out the light, shadows and reflections, so files stay short. [The format](docs/lconf.md) has everything, and [examples](examples) has pictures to start from.

## Install

This is an early alpha, so files may need changes for later versions.

1. Get `lisa` from [Releases](https://github.com/gameree-oss/lisa/releases) and put it in a folder on your `PATH`. Or, with [Rust](https://rustup.rs):

   ```sh
   cargo install --git https://github.com/gameree-oss/lisa --locked
   ```

2. In [Claude Code](https://claude.com/claude-code), add the plugin:

   ```
   /plugin marketplace add gameree-oss/lisa
   /plugin install lisa@lisa
   ```

Then ask for a picture, like "render a robot, seen from the side". To use an image of your own, copy it and ask for it.

## By hand

```sh
lisa look goblin.lconf      # Draw it, and print where the picture is
lisa export goblin.lconf    # Write the PNG
lisa parts goblin.lconf     # List the named parts
lisa help                  # Everything else
```

## License

[GPL-3.0](LICENSE)
