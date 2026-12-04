Bundled font (SIL Open Font License 1.1, see `Archivo-LICENSE.txt`):

* Archivo (https://github.com/Omnibus-Type/Archivo), the variable version with width (62–125%) and weight
  (100–900) axes; the only typeface in the app. The interface uses the width axis for hierarchy: the
  preset name is set wide, labels and lists narrower.

It is subset to drop the Unicode private-use area, and the tabular figures (`tnum`) are frozen in as the
default digits, so changing numbers (knob values, BPM, timestamps) don't jitter even where the
`font-feature-settings` in `global.css` isn't applied:

    pyftsubset X.ttf --unicodes="U+0000-D7FF,U+F900-FFFF" --layout-features='*' --name-IDs='*' --notdef-outline
    pyftfeatfreeze -f tnum X.subset.ttf X.ttf     # from opentype-feature-freezer
