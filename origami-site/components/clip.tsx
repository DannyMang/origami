"use client";

import { useEffect, useRef } from "react";

export function Clip({ name, className }: { name: string; className?: string }) {
  const video = useRef<HTMLVideoElement>(null);

  useEffect(() => {
    const element = video.current;
    if (!element || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    const watch = new IntersectionObserver(
      ([entry]) => {
        if (entry.isIntersecting) element.play().catch(() => {});
        else element.pause();
      },
      { rootMargin: "200px" },
    );
    watch.observe(element);
    return () => watch.disconnect();
  }, []);

  return (
    <video
      ref={video}
      className={className}
      src={`/media/${name}.mp4`}
      poster={`/media/${name}.jpg`}
      preload="none"
      loop
      muted
      playsInline
    />
  );
}
