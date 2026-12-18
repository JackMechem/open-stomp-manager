# Themes

Open Stomp Manager comes with a few themes, and you can change any of their colours, write your own CSS, or load a CSS file. All of it is in **App Settings** (the gear at the top right, or Ctrl+,) under **Appearance**.

## Built-in themes

| Theme | Looks like |
|---|---|
| **Match System** | Graphite when your computer is in dark mode, Daylight when it's in light mode. The default |
| **Graphite** | Neutral dark grey with a blue accent |
| **Slate** | Cool dark grey with a green accent |
| **Midnight** | Dark navy with a cyan accent |
| **Valve** | Warm dark grey with the amber of a valve amp's pilot light |
| **Oxblood** | Deep red-brown with a gold accent |
| **Haze** | Dark purple with a pink accent |
| **Daylight** | Light, for bright rooms, with a blue accent |
| **Tweed** | Light and warm like a tweed amp, with a red accent |
| **High Contrast** | Black and white with a yellow accent and stronger borders |

The choice is saved on your computer and applies straight away. In every theme the effect blocks in the signal chain keep the colours the pedal lights them in.

## Change colours in the app

Under **Customise**:

- **Colours** lists every colour of the theme, in four groups: **Backgrounds**, **Text**, **Accent** and **Effect Blocks**. Click a swatch to pick a new colour, or type any CSS colour next to it and press Enter. A colour you changed is shown in bold, and its reset button goes back to the theme's.
- **CSS** is a text editor for your own CSS, applied as you type. The colours you pick show up here in a `:root { }` block, so you can switch between the two. Tab indents; press Esc, then Tab, to leave the editor.
- **Save as File…** saves what you made as a `.css` file, to keep or share. **Reset All** asks *Remove all your colours and CSS?*; **Remove** removes them.
- **How to Make a Theme**, above them, opens this page.

Your colours and CSS stay on this computer and apply on top of the theme you picked, so changing the theme keeps them.

## Use a CSS file

If you'd rather edit in your own editor, use a CSS file. The app loads it after its own styles, on top of the theme you picked; your colours and CSS from **Customise** apply on top of the file.

1. In **App Settings > Appearance > CSS File**, click **Save a Starter File…** and save it somewhere you'll find it. The file lists every colour the app uses, with the Graphite values and a comment on each.
2. Click **Use It Now**, or later **Choose CSS File…** and pick the file.
3. Open the file in a text editor and change the values.
4. Switch back to the app: it reads the file again whenever its window comes to the front. **Reload** reads it straight away.

Once a file is in use, App Settings shows its name and path with **Reload**, **Change…** and **Remove**. **Remove** goes back to the built-in theme. The app remembers which file you chose, not a copy of it, so keep the file where it is.

If the file can't be read (moved, renamed, or not a `.css` file), App Settings says so and the app keeps the built-in theme.

## The colours

Set these on `:root`. Anything you leave out keeps the built-in theme's value.

| Variable | Used for |
|---|---|
| `--bg` | The window behind everything |
| `--surface` | The preset list, panels and dialogs |
| `--raised` | Buttons, fields and selected items |
| `--hover` | Anything under the pointer |
| `--line` | Borders and dividers |
| `--text` | Main text |
| `--text-2` | Labels and secondary text |
| `--text-3` | Hints and empty values |
| `--accent` | The logo, the active preset, switches, main buttons |
| `--accent-text` | Text on top of the accent colour |
| `--danger` | Errors and recording |
| `--success` | Success messages and the in-tune zone of the tuner |
| `--mod-gate`, `--mod-odfx`, `--mod-amp`, `--mod-cab`, `--mod-eq`, `--mod-mod`, `--mod-delay`, `--mod-reverb` | Each effect block: its light, its name and its knobs (`odfx` is Drive/FX, or OD/FX on the Open Stomp firmware) |
| `--mod-wah`, `--mod-split` | The Wah and Split blocks of the Open Stomp firmware |
| `--mod-loop`, `--mod-drum` | The looper and drum machine in the activity log |
| `--radius` | Corner rounding of panels and dialogs |
| `--radius-sm` | Corner rounding of buttons and fields |
| `--font` | The typeface |

For a light theme, also set `color-scheme: light;` so that menus, scrollbars and checkboxes follow.

### Example

A purple theme with a pink accent:

```css
:root {
  --bg: #20142a;
  --surface: #2a1b36;
  --raised: #362446;
  --hover: #3e2a50;
  --line: #4a3560;
  --accent: #ff6fb0;
  --accent-text: #20142a;
}
```

## Beyond colours

The file can hold any CSS, so you can also restyle parts of the interface: a bigger preset name, a different font you have installed, wider knobs. Each part of the interface has its own stylesheet in [`app/src/components/`](https://github.com/JackMechem/open-stomp-manager/tree/main/app/src/components) on GitHub; in a development build, `STOMP_DEV=devtools` opens the web inspector (see [Building](/manager/building)).

::: warning Class names can change
The variables above are meant for themes and will keep working. The app's class names aren't, and may change in any release, so rules that use them can stop applying after an update.
:::
