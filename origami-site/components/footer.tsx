import { links, version } from "./links";
import { Wheel } from "./wheel";

const items = [
  ["Docs", links.docs],
  ["Changelog", links.changelog],
  ["Download", links.download],
  ["GitHub", links.github],
  ["Privacy", links.privacy],
  ["Support", links.contact],
];

export function Footer() {
  return (
    <footer className="footer bleed">
      <nav aria-label="Footer">
        {items.map(([name, href]) => (
          <a key={name} href={href}>
            {name}
          </a>
        ))}
      </nav>
      <p>
        {version} · <a href={links.license}>GPL-3.0</a> · created by <a href={links.author}>Daniel Ung</a>
      </p>
      <Wheel />
    </footer>
  );
}
