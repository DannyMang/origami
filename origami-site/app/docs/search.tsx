"use client";

import { type KeyboardEvent as Key, useEffect, useRef, useState } from "react";

type Section = { title: string; url: string; excerpt: string; locations: number[] };
type Found = { meta: { title: string }; sub_results: Section[] };
type Pagefind = {
  init: () => Promise<void>;
  debouncedSearch: (query: string) => Promise<{ results: { data: () => Promise<Found> }[] } | null>;
};
type Hit = { url: string; title: string; section: string; excerpt: string };

const bundle = "/pagefind/pagefind.js";
let engine: Promise<Pagefind | null> | undefined;
const load = () =>
  (engine ??= import(/* turbopackIgnore: true */ bundle).then(
    (pagefind: Pagefind) => {
      pagefind.init();
      return pagefind;
    },
    () => null,
  ));

export function Search() {
  const input = useRef<HTMLInputElement>(null);
  const [query, setQuery] = useState("");
  const [hits, setHits] = useState<Hit[] | null>();
  const [active, setActive] = useState(0);

  const search = async (text: string) => {
    setQuery(text);
    setHits(undefined);
    if (!text.trim()) return;
    const pagefind = await load();
    if (!pagefind) return setHits(null);
    const found = await pagefind.debouncedSearch(text);
    if (!found) return;
    const pages = await Promise.all(found.results.slice(0, 6).map((r) => r.data()));
    if (input.current!.value !== text) return;
    setActive(0);
    setHits(
      pages.flatMap(({ meta, sub_results }) =>
        sub_results
          .toSorted((a, b) => b.locations.length - a.locations.length)
          .slice(0, 3)
          .map((s) => ({
            url: s.url.replace(/\.html(?=#|$)/, ""),
            title: meta.title,
            section: s.title === meta.title ? "" : s.title,
            excerpt: s.excerpt,
          })),
      ),
    );
  };

  useEffect(() => {
    const field = input.current!;
    const side = field.closest<HTMLElement>("[popover]")!;
    const key = (e: KeyboardEvent) => {
      const typing = (e.target as Element).matches("input, textarea, [contenteditable]");
      if (!(e.key === "k" && (e.metaKey || e.ctrlKey)) && (e.key !== "/" || typing)) return;
      e.preventDefault();
      if (!field.checkVisibility()) side.showPopover();
      field.focus();
    };
    const leave = (e: MouseEvent) => {
      if (!(e.target as Element).closest("a")) return;
      side.hidePopover();
      search("");
    };
    addEventListener("keydown", key);
    side.addEventListener("click", leave);
    return () => {
      removeEventListener("keydown", key);
      side.removeEventListener("click", leave);
    };
  }, []);

  useEffect(() => {
    document.getElementById(`hit-${active}`)?.scrollIntoView({ block: "nearest" });
  }, [active]);

  const key = (e: Key) => {
    if (e.key === "Escape") {
      search("");
      input.current!.blur();
    } else if (!hits?.length) return;
    else if (e.key === "Enter") document.querySelector<HTMLElement>(`#hit-${active} a`)!.click();
    else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      setActive((active + (e.key === "ArrowDown" ? 1 : hits.length - 1)) % hits.length);
    }
  };

  const status = !query.trim()
    ? ""
    : hits === undefined
      ? "Searching…"
      : hits === null
        ? "Search is available in the built site."
        : hits.length
          ? `${hits.length} ${hits.length === 1 ? "result" : "results"}`
          : `No results for “${query.trim()}”.`;

  return (
    <div className="search">
      <input
        ref={input}
        role="combobox"
        aria-label="Search docs"
        aria-expanded={!!hits?.length}
        aria-controls="hits"
        aria-autocomplete="list"
        aria-activedescendant={hits?.length ? `hit-${active}` : undefined}
        placeholder="Search docs"
        autoComplete="off"
        spellCheck={false}
        enterKeyHint="search"
        value={query}
        onFocus={load}
        onChange={(e) => search(e.target.value)}
        onKeyDown={key}
      />
      <kbd>/</kbd>
      <div className="found" onMouseDown={(e) => e.preventDefault()}>
        <p role="status">{status}</p>
        <ul id="hits" role="listbox" aria-label="Search results">
          {hits?.map((hit, i) => (
            <li key={i} id={`hit-${i}`} role="option" aria-selected={i === active}>
              <a href={hit.url} tabIndex={-1}>
                <b>{hit.title}</b>
                {hit.section && <span>{hit.section}</span>}
                <p dangerouslySetInnerHTML={{ __html: hit.excerpt }} />
              </a>
            </li>
          ))}
        </ul>
      </div>
    </div>
  );
}
