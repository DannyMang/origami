import type { MetadataRoute } from "next";
import { pages } from "./docs/pages";

export const dynamic = "force-static";

export default function sitemap(): MetadataRoute.Sitemap {
  return ["/", "/download", ...pages().map((page) => page.href)].map((path) => ({
    url: `https://origami.video${path}`,
  }));
}
