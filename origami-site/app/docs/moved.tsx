"use client";

import { useEffect } from "react";

const moved = ["#settings", "#shortcuts", "#keyboard-mode", "#commands", "#layout", "#menus"];

export function Moved() {
  useEffect(() => {
    if (moved.includes(location.hash)) location.replace("/docs/shortcuts-and-settings" + location.hash);
  }, []);
  return null;
}
