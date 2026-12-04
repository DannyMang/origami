import { links } from "./links";

const shipped = [
  { title: "Comments for agents", body: "Pin a note on the picture for your coding agent to read and check off." },
  { title: "Drop files on the timeline", body: "Drag video, sound, pictures or .srt files in from Finder." },
  { title: "3D models", body: "Place a glTF, FBX or OBJ model in the scene like any other clip." },
  { title: "Lights and shadows", body: "Add a light and let clips and models cast shadows on each other." },
  { title: "Agents", body: "Claude Code can see the playhead, the selected clip and any frame of your video." },
  { title: "Merge", body: "When the script changes on disk while you edit, both sets of changes are kept." },
];

export function Shipped() {
  return (
    <section className="section shipped bleed">
      <div className="shipped-head">
        <h2>Changelog</h2>
        <a href={links.changelog}>Read the changelog →</a>
      </div>
      <div className="cards">
        {shipped.map((item) => (
          <div key={item.title}>
            <h3>{item.title}</h3>
            <p>{item.body}</p>
          </div>
        ))}
      </div>
    </section>
  );
}
