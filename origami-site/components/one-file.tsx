const points = [
  {
    title: "Edit by typing or dragging",
    body: "Write your edit as a script, or drag clips on the timeline.",
  },
  {
    title: "Share and reproduce your teammate's work easily",
    body: "Send your video script instead of having to re-explain what you did in Premiere.",
  },
  {
    title: "Stays on your Mac",
    body: "Your scripts, footage and exports are kept locally on your machine.",
  },
];

export function OneFile() {
  return (
    <section className="section bleed">
      <h2>Your entire video edit in one file.</h2>
      <div className="columns">
        {points.map((point) => (
          <div key={point.title}>
            <h3>{point.title}</h3>
            <p>{point.body}</p>
          </div>
        ))}
      </div>
    </section>
  );
}
