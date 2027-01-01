# Luxpaint

A sketchbook for light: you paint the light, the app finds the source.

<!-- only on the project's page, not in the help -->
![Light painted by hand, a room lit by it, and the same room in false color](app/welcome.jpg)

**[Open Luxpaint](https://electricgobo.github.io/luxpaint/)**. On a tablet it comes up with larger buttons and hands instead of keys, still a trial. It runs in the browser, nothing to install and no account. This is version 0.2, a preview.

You light a room as you would sketch it: brush light onto a wall, let go, and Luxpaint places lamps that make it. Move them, dim them, change their kind, and see at once how many lux arrive or how many times brighter one place is than another. Made for lighting designers, architects and everyone who thinks in light.
<!-- end -->

## A preview, not a calculation

Luxpaint is for artistic and educational purposes only. It is no replacement for a lighting planning tool.

The lux values are not calibrated. They are good enough to judge an idea, to compare two ideas and to talk about "about 200 lux here". They prove nothing about a standard, an escape route or a workplace. Use DIALux, Relux or a similar tool for that, with the real luminaires.

What was checked, with an earlier version, before the shadows were made finer; the comparison will be repeated: in eight rooms, from empty to a museum with ten people, the light was compared with Radiance 6.0, a lighting simulation that many lighting designers trust. Five kinds of lamps each: two spotlights, a linear light, a pendant and an uplight, with the same candela on both sides. The average light agreed within 5 % in all forty cases, and within 2 % for linear lights and pendants. The light straight from the lamp was nearly the same. Single places are further off, mostly by a few per cent, but in dark corners, close to a bright pool or under a ball by much more. Wallwashers were left out, because they are simplified here. Radiance was only used to compare; it is not part of Luxpaint, and its makers have nothing to do with it. It was also compared with one real, measured room (CIE 171, four lamps, 49 points, grey and black walls). How the lamps spread their light had to be estimated from the black room. The grey room then came out 5 and 8 % darker on average than measured, single points up to 14 % off. It was a simple, empty room; furnished rooms, spots and wallwashers were not checked this way, and nothing was compared with DIALux.

## What it needs

A computer or tablet with a current browser that knows WebGPU, such as Chrome, Edge or Safari. A phone is too small. Everything is calculated on your own device, nothing is sent anywhere.

## Keys

On Windows and Linux, Ctrl stands for Command and Alt for Option.

| Key | What it does |
|---|---|
| B, U, G, F | Brush, Blur, Gradient, Fill |
| 1, 2, 3 | Lighten, darken, erase |
| Hold Option or X | Darken while you hold it |
| [ and ] | Smaller and larger brush |
| Command-drag | Sideways the size of the brush, up and down its strength |
| Enter | Find all lights again |
| Hold Tab | See what you painted |
| H | Edit: move objects, lights and walls. H again goes back to painting |
| F | With an object selected: zoom to it |
| Shift D | In Edit: duplicate the object |
| Option-drag a lamp | The height of a pendant or a linear light |
| Backspace | Remove the light you point at, or the selected object |
| V | Analysis on and off |
| L, N, C | Lights, numbers, isolines |
| Command 1 to 6 | Analysis, lights, grid, numbers, isolines, outlines |
| Right-drag, two fingers | Turn the view |
| Shift-drag | Move the view |
| Pinch, wheel | Zoom |
| W A S D, Q, E | Move through the room, down and up |
| Home, Command 0 | Show the whole room |
| Command + and - | Larger and smaller interface |
| Command Z, Shift Command Z | Undo, redo |
| Command N, O, S | New, open, save. With Shift, S saves as |
| Command E | Export as JPG |
| Command comma | Settings |
| F1 | This help |
| Escape | Close a panel, cancel a movement |

## What is simplified

- The lights are generic, not products: downlights, spotlights, wallwashers, linear lights, pendants and uplights. Real luminaires spread their light differently. A wallwasher here is one continuous strip. Working with your own IES files is planned.
- For the light, every surface is matt in its color. Gloss and metal only show in the picture, they throw no reflected light patterns.
- Glass lets light and view straight through. It doesn't bend or dim them.
- There is no daylight yet. It is planned for a later version.
- Of a loaded 3D file only the shape is taken, no colors or textures. Each of its triangles holds one value of light, so shadows on it are soft.
- The room is divided into small patches of about 6 cm. In rooms with more than about 240 square metres of surface they grow, so edges and shadows get coarser.

## How it works

- Paint light onto the room. When you let go, the app looks for lights that make it. Lights already placed stay where they are.
- In the Analysis view, the Strength slider shows how many lux a stroke adds. Once lights are found, the number at the pointer is what they really give there.
- Every light has a small dot where it lands. Drag the dot and the lamp follows. Drag the lamp and its light stays in place; a pendant or a linear light moves as a whole.
- Pull the edge around a light and it gets wider or longer. Seen from the side without perspective, the lines of its cone do the same.
- The height of a pendant or a linear light: drag it with Option held, or go to a side view without perspective, where it goes up and down without a key. Pulled down low they stand on the floor or on a table instead of hanging; a linear light pulled all the way down lies on the floor and shines up. Pull the ring around them outwards and the light turns from down, to all around, to only up.
- The dot of a wallwasher sits where its wall is brightest: drag it up or down to aim the light. The smaller dot shows where the light is half as bright: far away for a long soft gradient, close for a narrow band. Bring the lamp close to the wall for grazing light.
- Click a light for its options: another kind, a pendant for example, its color, its dimmer, its light output in lumens, its beam angle, the number of lamps, on and off. While you dim it, the lux stand where its light lands. Point at a light and press Backspace to remove it. The painting goes along.
- Paint in a light and it gets brighter or darker. Solve leaves a light you moved by hand alone from then on; double-click its dot to unlock it.
- Surfaces you never touch are undecided: the app may light them a little. The round button between size and strength switches the brush between lighten and darken. What you darken stays dark.
- Erase (key 3, or in the Tools menu) takes your paint off again, and the app decides there once more. It works with the brush, the fill and the gradient. Key 1 or the round button paints again.
- Blur softens what you painted, and the lights follow. A gradient runs straight or at 45 degrees; hold Option to draw it freely.
- Paint the ceiling and the light comes from below: from uplights on the floor, or from wallwashers on a side wall.
- The lights menu at the top shows which lights are in the room. You paint, and the app finds the kind of light that suits. Click the menu for what concerns all lights together: how closely they follow the painting, finding them again, and rules: five ready-made ones to switch on and off. Rules guide what the app places, never your own hand.
- In Analysis, the switch above the scale has "lux" and "ratio". Ratio compares brightness instead of lux: the ring counts as 1, and ×5 is a place that looks five times as bright, its color included (cd/m², gloss left out). Drag the ring to compare with another place.
- At the top right, Analysis switches between the rendered room and lux in false color. Overlays, first in the settings, shows or hides lights, grid, numbers, isolines and outlines. The light and the analysis each remember their own; Analysis begins with grid, numbers and curves.
- The menu has seven examples to try: a Cornell box, a gallery, a museum and others.
- To put something into the room, press the pointing finger at the right end of the lower bar (Edit) and pick a shape. There you also move things and lights. Walls, floor and ceiling show themselves when you point at them: click one to choose it, then color it, or drag it anywhere to change the room. Things click into place; hold Option to place them freely.
- The plus at the end of the shapes loads a 3D file: OBJ, STL or glTF (without compression). You can also drop one on the window. Up to 4,000 triangles in all models together; from 1,500 on Luxpaint warns that it gets slower. For more, simplify the model first, for example in Blender. The size is taken as metres, or as centimetres or millimetres if it would be too large. The point on top makes it larger or smaller, "Tip over" turns one that lies on its side. The model is saved inside the painting. Use only models you are allowed to use.
- While you drag a light, a thing or a wall, the room turns into a calm grey drawing. The light comes back once it is worked out.
- One bar at the bottom holds the tools, size and strength, Edit, and undo and redo. The round button between size and strength switches between lighten and darken. While you paint, the lux show beside the brush.
- A saved painting opens just as you left it: the view, Analysis or not, the overlays, the tool, which lights are on, and its rules.
- New starts afresh: an empty room, and all settings and rules as they were at the very first start.
- Settings hold the exposure and the white balance of the picture. Light of the temperature you set there looks white, warmer light looks warm. Both only change how it looks, never the lux, and are saved with the painting.
- The pipette beside White balance picks it from the picture: click something that should look white, a white wall or a grey ball. A red wall tells it little.
- Filmic curve (an ACES-style tone map), also in the settings, gives deeper shadows and softer highlights, like film. Without it the picture is softer. Contact shadow makes it darker where things touch, so that they stand firmly. The lux stay the same.
- Orthographic view, the button beside Analysis, takes away the perspective. Turn the room until you are close to a view known from drawings, and it snaps into place: from above, from below, from any side or corner, or isometric. You can paint there as usual.
- Markup color draws the lights and their handles in white or yellow; with Kelvin each light is drawn in its own color, from warm to cool. The brush is always white. Cone length sets how far the light of a lamp is drawn, Line opacity how clearly its edges show, and Fill opacity fills the whole cone with a soft tone that fades out with its lines; at 0 it is off.
- Export in the menu saves the room as you see it, without the bars, as JPG or PNG. The overlays are in it too, and in the Analysis the scale. glTF saves the room as a 3D file with the light baked in, for the web or Blender; reflections are not in it. If there are people in it, keep the credit for them, see below.

<!-- only on the project's page, not in the help -->
## Building it

Luxpaint is written in Rust, the window with egui and wgpu, the light engine by itself: light from wall to wall by radiosity, no random rays, so no grain. It needs Rust 1.101 and, for the small server, Python 3. Once, with a connection:

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.131 --locked --root .tools
./dev.sh cargo fetch --locked --manifest-path app/Cargo.toml
```

Then build the page into `out/web`, show it on http://localhost:8231, and run the tests:

```sh
PROFILE=web ./web.sh
python3 web/serve.py
./dev.sh cargo test --offline --manifest-path app/Cargo.toml
```

| Folder | What is in it |
|---|---|
| `app` | What you see and touch |
| `light` | The light engine and the search for lamps |
| `web` | The page around it |
| `docs` | The finished page |
| `examples`, `people` | Rooms to try, and where the people come from |
<!-- end -->

## Licence

© 2026 Axel Groß. All rights reserved. The code is here to be read; please ask before you use it. The font Inter comes under the SIL Open Font License. The licences of all programming packages inside are in `licences.txt` beside the page.

The people are based on "WIP - Lowpoly People - 1" (https://sketchfab.com/3d-models/wip-lowpoly-people-1-8cfd467af4334ea384d854109865f939) by Loïc Norgeot (https://sketchfab.com/norgeotloic), licensed under CC BY 4.0 (http://creativecommons.org/licenses/by/4.0/). Changed: ten of them picked, simplified and scaled.
