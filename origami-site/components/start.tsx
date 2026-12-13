"use client";

import { useEffect, useState, type ReactNode } from "react";

type Chips = { getHighEntropyValues(hints: string[]): Promise<{ architecture?: string }> };

export function Start({ dmg, docs, children }: { dmg: string; docs: string; children: ReactNode }) {
  const [fits, setFits] = useState<boolean>();

  useEffect(() => {
    const mac = /Macintosh/.test(navigator.userAgent) && navigator.maxTouchPoints < 2;
    const chips = (navigator as Navigator & { userAgentData?: Chips }).userAgentData;
    if (!mac || !chips) return setFits(mac);
    chips.getHighEntropyValues(["architecture"]).then(
      ({ architecture }) => setFits(architecture !== "x86"),
      () => setFits(true),
    );
  }, []);

  if (fits === false)
    return (
      <div className="get-body">
        <h1>Origami needs a Mac with Apple silicon</h1>
        <p>
          It runs on M-series Macs with macOS 15 or later, and this device is not one. Open this page on that Mac, or{" "}
          <a href={dmg}>download the disk image anyway</a>.
        </p>
        <p>
          The <a href={docs}>docs</a> show what it does.
        </p>
      </div>
    );
  return (
    <>
      {fits && <iframe src={dmg} hidden />}
      {children}
    </>
  );
}
