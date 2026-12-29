import type { Metadata } from "next";
import { notFound } from "next/navigation";
import { Footer } from "@/components/footer";
import { links } from "@/components/links";
import { Copy } from "../copy";
import { Moved } from "../moved";
import { pages } from "../pages";
import { Search } from "../search";
import { Spy } from "../spy";
import "../docs.css";

type Props = PageProps<"/docs/[[...slug]]">;

const description = "Origami is a video editor for the Mac where the edit is a short JavaScript file.";
const privacy = "What Origami and origami.video send, what stays on your Mac, and how to turn each request off.";

const find = async (params: Props["params"]) => {
  const { slug = [] } = await params;
  const site = pages();
  return { site, page: site.find((p) => p.slug.join() === slug.join()) ?? notFound() };
};

export const generateStaticParams = () => pages().map(({ slug }) => ({ slug }));

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  const { page } = await find(params);
  const title = `${page.name} · Origami Docs`;
  const about = page.slug[0] === "privacy" ? privacy : description;
  return {
    title,
    description: about,
    alternates: { canonical: page.href },
    openGraph: { title, description: about, type: "website", url: page.href, siteName: "Origami" },
  };
}

export default async function Docs({ params }: Props) {
  const { site, page } = await find(params);
  const toc = page.links.join("");
  const nav = site.map((p) =>
    p === page
      ? `<a href="${p.href}" aria-current="page">${p.title}</a><div>${toc}</div>`
      : `<a href="${p.href}">${p.title}</a>`,
  );
  return (
    <>
      <div className="docs">
        <header>
          <b>
            <a href="/">origami</a>
          </b>
          <span>DOCS</span>
          <a href={links.github}>Source</a>
          <a href={links.dmg}>Download for Mac</a>
          <button type="button" popoverTarget="pages">
            <span>Menu</span>
            <span>Close</span>
          </button>
        </header>
        <div className="wrap">
          <div id="pages" className="side" popover="auto">
            <Search />
            <nav aria-label="Docs pages" dangerouslySetInnerHTML={{ __html: nav.join("") }} />
            <footer>
              <a href={links.github}>Source</a>
              <a href={links.dmg}>Download for Mac</a>
            </footer>
          </div>
          <aside dangerouslySetInnerHTML={{ __html: `<b>On this page</b>${toc}` }} />
          <main data-pagefind-body dangerouslySetInnerHTML={{ __html: page.body }} />
        </div>
        {page.slug[0] === "editor" && <Moved />}
        <Spy />
        <Copy />
      </div>
      <Footer />
    </>
  );
}
