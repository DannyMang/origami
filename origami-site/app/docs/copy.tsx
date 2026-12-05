"use client";

import { useEffect } from "react";

export function Copy() {
  useEffect(() => {
    const copy = (e: MouseEvent) => {
      const button = (e.target as Element).closest(".docs .snippet button");
      if (!button) return;
      navigator.clipboard.writeText(button.previousElementSibling!.textContent!).then(() => {
        button.setAttribute("data-copied", "");
        setTimeout(() => button.removeAttribute("data-copied"), 1500);
      });
    };
    addEventListener("click", copy);
    return () => removeEventListener("click", copy);
  }, []);
  return null;
}
