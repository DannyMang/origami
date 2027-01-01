pub const GUIDES: [(&str, &str); 10] = [
    ("basics", include_str!("../../docs/pages/01-basics.md")),
    ("video", include_str!("../../docs/pages/02-video.md")),
    ("arranging", include_str!("../../docs/pages/03-arranging.md")),
    ("methods", include_str!("../../docs/pages/04-methods.md")),
    ("color", include_str!("../../docs/pages/05-color.md")),
    ("motion", include_str!("../../docs/pages/07-motion.md")),
    ("3d", include_str!("../../docs/pages/07-space.md")),
    ("formats", include_str!("../../docs/pages/07-supported-formats.md")),
    ("editor", include_str!("../../docs/pages/06-editor.md")),
    ("shortcuts", include_str!("../../docs/pages/06-shortcuts-and-settings.md")),
];

pub struct Def {
    pub name: &'static str,
    pub args: &'static str,
    pub method: bool,
    pub about: &'static str,
}

const fn global(name: &'static str, args: &'static str, about: &'static str) -> Def {
    Def {
        name,
        args,
        method: false,
        about,
    }
}

const fn method(name: &'static str, args: &'static str, about: &'static str) -> Def {
    Def {
        name,
        args,
        method: true,
        about,
    }
}

pub const DEFS: &[Def] = &[
    global(
        "settings",
        "{ fps, size, preview, proxy, shutter }",
        "Sets frame rate and output size. preview is \"auto\", \"full\", \"half\" or \"quarter\"; proxy: false scrubs without camera sidecar files; shutter blurs moving clips in 3D, as a shutter angle in degrees from 0 (off) to 720.",
    ),
    global("video", "path", "Loads a video file."),
    global("sound", "path", "Loads an audio file."),
    global("image", "path", "Loads a still image."),
    global(
        "model",
        "path, { light, unit, animation }",
        "Loads a 3D model from a .glb, .gltf, .fbx or .obj file, sized to half the frame. light is an HDR or EXR image to light it with; unit is how many frame widths one metre is, and keeps the model's own size and origin; animation names which of the file's animations plays. Needs the 3D plugin.",
    ),
    global(
        "text",
        "words, { size, color, font, background, outline, outlineWidth, align, width }",
        "Draws text, centered. background is a colour behind the words; outline is a colour drawn around the letters, outlineWidth pixels wide; align is \"left\", \"center\" or \"right\"; width is the widest a row may be as a share of the frame, like 0.8, and longer text wraps.",
    ),
    global(
        "caption",
        "words, { size, color, font, background, outline, outlineWidth, align, width }",
        "Draws smaller text near the bottom, wrapped at 0.9 of the frame's width; width: null keeps it on one row.",
    ),
    global(
        "captions",
        "path, { size, color, font, background, outline, outlineWidth, align, width }",
        "Loads every caption from an .srt file. The options style every caption.",
    ),
    global(
        "color",
        "color",
        "Fills the frame with a color: \"#rgb\", \"#rrggbb\", or with transparency \"#rgba\", \"#rrggbbaa\".",
    ),
    global(
        "rect",
        "width, height, { color, radius }",
        "Draws a rectangle, centered. Size and corner radius in pixels.",
    ),
    global(
        "line",
        "x1, y1, x2, y2, { color, width }",
        "Draws a line between two points given as fractions of the frame. Width in pixels.",
    ),
    global(
        "path",
        "points, { color, curve, width, closed, dash, dashOffset }",
        "Draws a filled shape through points given as fractions of the frame, or with a width the line through them. curve: true rounds it through every point; dash: [12, 8] breaks the line up.",
    ),
    global(
        "star",
        "points, outer, inner, { color }",
        "Draws a star, centered. Its outer and inner radius are in pixels.",
    ),
    global(
        "camera",
        "{ lens, aperture, focus }",
        "Looks at the clips that have a depth. lens in mm; an aperture, in pixels as in After Effects, blurs what is away from focus, a distance in frame widths.",
    ),
    global(
        "light",
        "{ kind, color, power, cone, shadow, darkness, diffusion }",
        "Lights the models and throws shadows; posed like a camera. kind is \"parallel\", \"spot\" or \"point\"; cone in degrees, for a spot; shadow: true makes it cast shadows, darkness 0 to 1 deep and softened by diffusion.",
    ),
    global(
        "empty",
        "",
        "Draws nothing, but can be a parent: clips given .parent(it) move, turn and scale with it.",
    ),
    global("cat", "...clips", "Plays clips one after another."),
    global("stack", "...clips", "Plays clips at the same time. Later clips draw on top."),
    global(
        "dissolve",
        "seconds",
        "Goes between two clips of a cat and mixes one into the next, 1 second unless given.",
    ),
    global(
        "keys",
        "[time, value, ease], ...",
        "Animates through values. Time in seconds, negative from the end, or \"50%\".",
    ),
    global("delay", "value, seconds", "Starts an animated value later."),
    global("bezier", "x1, y1, x2, y2", "A custom ease for a key."),
    global(
        "add",
        "value, number",
        "Adds a number to a followed value: add(title.pos.y, -0.06).",
    ),
    global("mul", "value, number", "Multiplies a followed value: mul(title.scale, 2)."),
    method("trim", "start, end", "Keeps the source between two times."),
    method("for", "duration", "Sets how long the clip lasts."),
    method("at", "time", "Sets when the clip starts inside its group."),
    method("shift", "seconds", "Moves the clip later, or earlier if negative."),
    method("speed", "factor", "Plays faster or slower."),
    method("reverse", "", "Plays backwards, sound included."),
    method("volume", "factor", "Scales loudness."),
    method("mute", "", "Silences the clip."),
    method(
        "fade",
        "in, out",
        "Fades in and out, in seconds. Two more numbers bend the curves: 0.5 is straight.",
    ),
    method("loop", "count", "Repeats the clip."),
    method("scale", "factor", "Resizes the picture. A number, a function of time, or keys."),
    method(
        "pos",
        "x, y",
        "Places the top-left corner, as fractions of the frame. Each takes a number, a function of time, or keys.",
    ),
    method("opacity", "amount", "Fades the picture. 0 to 1, a function of time, or keys."),
    method("rotate", "degrees", "Turns the picture. A number, a function of time, or keys."),
    method(
        "depth",
        "distance",
        "Puts the clip in 3D, this many frame widths behind the picture plane (negative is nearer). The camera then decides what is in front.",
    ),
    method(
        "rotateX",
        "degrees",
        "Tips the clip about its horizontal middle, in 3D: negative lays it back like a floor.",
    ),
    method(
        "rotateY",
        "degrees",
        "Swings the clip about its vertical middle, in 3D, like a door.",
    ),
    method(
        "parent",
        "clip",
        "Carries the clip along with an empty or another clip: it follows the parent's moves, and turns and scales about the parent.",
    ),
    method(
        "follow",
        "path, share",
        "Rides a path: the clip sits a share of the way along it, 0 to 1, wherever the path is put. A camera also turns to look where the path goes.",
    ),
    method("centered", "", "Makes pos place the clip's middle instead of its top-left corner."),
    method(
        "aim",
        "x, y, depth",
        "Points a camera or a light at a place, x and y as shares of the frame and depth in frame widths, wherever the camera moves.",
    ),
    method(
        "casts",
        "on",
        "Makes the clip cast shadows from lights that have shadow: true. \"only\" hides the clip and keeps its shadow; false turns it off.",
    ),
    method(
        "accepts",
        "on",
        "Whether shadows fall on the clip. false stops them; \"only\" draws nothing but the shadows, a shadow catcher.",
    ),
    method(
        "camera",
        "name",
        "On a model: the camera the file holds, by name or the first, as a camera clip that rides the model.",
    ),
    method(
        "light",
        "name, options",
        "On a model: a light the file holds, by name or the first, as a light clip that rides the model. options are those of light().",
    ),
    method(
        "merge",
        "",
        "Draws a stack or cat as one picture, so methods change that picture as a whole.",
    ),
    method(
        "matte",
        "clip, mode",
        "Shows the clip only through another clip. mode is \"alpha\", \"alphaInverted\", \"luma\" or \"lumaInverted\".",
    ),
    method(
        "blend",
        "mode",
        "How the clip mixes with what is under it: \"normal\" or \"multiply\".",
    ),
    method(
        "fps",
        "rate",
        "Plays the clip at its own lower frame rate, so movement steps. Above 0, up to 240.",
    ),
    method(
        "shown",
        "share",
        "Shows the first share of the letters. 0 to 1, a function of time, or keys.",
    ),
    method(
        "each",
        "\"char\", (i, n) => ({ opacity, x, y, scale, rotate })",
        "Animates every char, word or line of the text on its own.",
    ),
    method("temperature", "amount", "Cooler (negative) or warmer (positive). -100 to 100."),
    method("tint", "amount", "Green (negative) or magenta (positive). -100 to 100."),
    method("saturation", "amount", "Overall colour strength. 0 to 200, default 100."),
    method("exposure", "stops", "Overall brightness in stops. -5 to 5."),
    method("contrast", "amount", "Pushes midtones apart or together. -100 to 100."),
    method("highlights", "amount", "Brightens or darkens bright areas. -100 to 100."),
    method("shadows", "amount", "Brightens or darkens dark areas. -100 to 100."),
    method("whites", "amount", "Sets the white clipping point. -100 to 100."),
    method("blacks", "amount", "Sets the black clipping point. -100 to 100."),
    method("look", "name, intensity", "Applies a look from a .cube file or a built-in name."),
    method("inputLut", "path", "Applies a technical LUT before every other colour step."),
    method("fadedFilm", "amount", "Lifts blacks and lowers whites. 0 to 100."),
    method("sharpen", "amount", "Not built yet: accepted, does nothing."),
    method("vibrance", "amount", "Saturation that favours dull colours. -100 to 100."),
    method("shadowTint", "{ hue, amount }", "Tints the shadows."),
    method("highlightTint", "{ hue, amount }", "Tints the highlights."),
    method(
        "tintBalance",
        "amount",
        "Moves the split between shadow and highlight tint. -100 to 100.",
    ),
    method("curve", "channel, points", "Tone curve on luma, red, green or blue."),
    method("hueVsSat", "points", "Changes saturation for a range of hues."),
    method("hueVsHue", "points", "Shifts a range of hues to another hue."),
    method("hueVsLuma", "points", "Changes brightness for a range of hues."),
    method("lumaVsSat", "points", "Changes saturation by brightness."),
    method("satVsSat", "points", "Changes saturation by existing saturation."),
    method(
        "wheel",
        "range, { hue, amount, luma }",
        "Colour offset in shadows, midtones or highlights.",
    ),
    method("hslSecondary", "{ key, refine, correction }", "Corrects one colour range only."),
    method(
        "duotone",
        "dark, light",
        "Repaints the picture in two colours by brightness: black becomes the first, white the second.",
    ),
    method(
        "vignette",
        "{ amount, midpoint, roundness, feather }",
        "Darkens or lightens the edges.",
    ),
    method(
        "lens",
        "degrees",
        "Bends the picture like a wide lens: positive curves it into a barrel, negative pinches. -170 to 170, a function of time, or keys.",
    ),
    method(
        "blur",
        "radius",
        "Softens the picture. Radius in pixels, 0 and up, a function of time, or keys.",
    ),
    method(
        "levels",
        "black, white, \"alpha\"",
        "Stretches the tones between black and white, shares from 0 to 1. \"alpha\" works on how solid the picture is.",
    ),
    method(
        "noise",
        "amount, seed",
        "Adds grain. Amount 0 to 1; the seed picks the pattern, and a function of time makes it move.",
    ),
    method(
        "fractal",
        "{ scale, seed }",
        "Replaces the colours with soft grey clouds. scale is the biggest clouds in pixels.",
    ),
    method(
        "roughen",
        "{ border, scale, sharpness, seed }",
        "Eats into the edges with a ragged line, like torn paper or ink.",
    ),
    method(
        "displace",
        "{ amount, size, seed }",
        "Pushes every pixel a short way so the picture ripples. amount and size in pixels.",
    ),
];

pub fn guide(topic: Option<&str>) -> Option<String> {
    let Some(topic) = topic else {
        let defs = DEFS
            .iter()
            .map(|d| format!("- `{}{}({})`: {}\n", if d.method { "." } else { "" }, d.name, d.args, d.about));
        return Some(include_str!("agent.md").chars().chain(defs.collect::<String>().chars()).collect());
    };
    GUIDES.iter().find(|g| g.0 == topic).map(|g| g.1.into())
}
