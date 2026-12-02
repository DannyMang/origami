"use client";

import { useEffect } from "react";

export function Spy() {
  useEffect(() => {
    const lists = [".docs aside a", ".docs nav div a"].map((q) => [
      ...document.querySelectorAll<HTMLAnchorElement>(q),
    ]);
    const heads = lists[0].map((a) => document.getElementById(decodeURIComponent(a.hash.slice(1))));
    const spy = () => {
      const end = innerHeight + scrollY >= document.documentElement.scrollHeight - 2;
      const at = end
        ? heads.length - 1
        : Math.max(
            0,
            heads.findLastIndex((h) => h && h.getBoundingClientRect().top <= 80),
          );
      for (const links of lists) {
        links.forEach((a, i) =>
          i === at ? a.setAttribute("aria-current", "true") : a.removeAttribute("aria-current"),
        );
        links[at]?.scrollIntoView({ block: "nearest" });
      }
    };
    addEventListener("scroll", spy, { passive: true });
    addEventListener("resize", spy);
    spy();
    return () => {
      removeEventListener("scroll", spy);
      removeEventListener("resize", spy);
    };
  }, []);
  return null;
}
