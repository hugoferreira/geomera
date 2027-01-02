"""Transcode the repository's editor media for on-demand playback."""
from html import escape
import shutil
import subprocess


def build_media(site, root):
    if not shutil.which("ffmpeg"):
        raise ValueError("Install ffmpeg to build the editor screenshots and clips.")
    subprocess.run(["ffmpeg", "-v", "error", "-i", str(root / "assets/geomera.png"),
                    "-vf", "scale=80:80:flags=lanczos", "-frames:v", "1",
                    str(site.path / "assets/geomera.png")], check=True)
    output = site.path / "media"
    output.mkdir()
    for name in ("editor-preview", "editor-spline-preview"):
        subprocess.run(["ffmpeg", "-v", "error", "-i", str(root / f"docs/{name}.png"),
                        "-frames:v", "1", "-c:v", "mjpeg", "-q:v", "2",
                        str(output / f"{name}.jpg")], check=True)
    clips = {
        "slotted-flange-drag": ("00:00:04.000", "A drag reshapes the slotted flange. Its hatching and dimensions follow."),
        "slotted-flange-drag-detail": ("00:00:02.500", "The flange profile follows a point moved on the canvas."),
        "hatched-spline-drag": ("00:00:04.090", "Moving control point B changes the spline and its hatched region."),
    }
    for name, (end, description) in clips.items():
        site.write(f"media/{name}.vtt", f"WEBVTT\n\n00:00:00.000 --> {end}\n{description}\n")
        source = str(root / f"docs/{name}.gif")
        subprocess.run(["ffmpeg", "-v", "error", "-i", source, "-frames:v", "1",
                        "-c:v", "mjpeg", "-q:v", "3",
                        str(output / f"{name}.jpg")], check=True)
        subprocess.run(["ffmpeg", "-v", "error", "-i", source, "-an", "-c:v", "libx264",
                        "-crf", "26", "-preset", "medium", "-threads", "2", "-pix_fmt", "yuv420p",
                        "-movflags", "+faststart", str(output / f"{name}.mp4")], check=True)


def editor_media(site, html):
    marks = [("1", 27, 21), ("2", 65, 34), ("3", 78, 3.3), ("4", 13, 98)]
    marker_html = "".join(f'<span style="left:{x}%;top:{y}%">{number}</span>' for number, x, y in marks)
    screenshot = f'''
<figure class="editor-shot figure">
  <div class="annotated-photo"><img src="{site.href("media/editor-preview.jpg")}" width="1600" height="1003"
       alt="Geomera’s source pane on the left and a dimensioned, hatched slotted flange on the canvas on the right.">
       <div aria-hidden="true">{marker_html}</div></div>
  <figcaption>Repository screenshot from the v0.1.0 era. The positions identify the source, preview, canvas controls, and status.</figcaption>
  <ol class="screen-key"><li>Source pane with the sketch and constraint rows.</li>
  <li>Preview with selectable geometry and a driving dimension.</li>
  <li>Toolbar for the grid, zoom, fit, clipboard, and save.</li>
  <li>Solve status with counts for the selected geometry.</li></ol>
</figure>'''
    descriptions = {
        "slotted-flange-drag": ("Slotted flange drag", "Dragging a point updates the flange outline, dimensions, and hatching while source and canvas stay in sync.", 1040, 652),
        "slotted-flange-drag-detail": ("Canvas close-up", "The pointer moves the flange endpoint and its driven parts follow on the canvas.", 710, 400),
        "hatched-spline-drag": ("Spline control-point drag", "Dragging control point B changes the rational spline and the boundary of its hatching.", 596, 596),
    }
    for name, (label, narration, width, height) in descriptions.items():
        clip = f'''<figure class="editor-clip figure"><video controls playsinline preload="none"
          poster="{site.href(f"media/{name}.jpg")}" width="{width}" height="{height}" aria-label="{escape(label)}">
          <source src="{site.href(f"media/{name}.mp4")}" type="video/mp4">
          <track kind="captions" label="English" srclang="en" src="{site.href(f"media/{name}.vtt")}"></video>
          <figcaption>{escape(narration)} <a href="{site.href(f"media/{name}.mp4")}">Download MP4</a></figcaption></figure>'''
        if name == "slotted-flange-drag-detail":
            clip = '<details class="editor-shot"><summary>See the canvas close-up</summary>' + clip + '</details>'
            html = html.replace("<p>{{detail-clip}}</p>", clip)
        else:
            html = html.replace(f"<p>{{{{clip {name}}}}}</p>", clip)
    spline = f'''<details class="editor-shot"><summary>See the full spline workspace</summary>
      <figure class="figure"><img src="{site.href("media/editor-spline-preview.jpg")}" width="1600" height="1003"
      loading="lazy" alt="The rational quarter-circle source and its hatched profile in the editor.">
      <figcaption>Repository screenshot from the v0.1.0 era.</figcaption></figure></details>'''
    return (html.replace("<p>{{editor-screenshot}}</p>", screenshot)
            .replace("<p>{{spline-screenshot}}</p>", spline))
