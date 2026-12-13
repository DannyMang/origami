import type { Metadata } from "next";
import { Footer } from "@/components/footer";
import { links } from "@/components/links";
import { Nav } from "@/components/nav";

export const metadata: Metadata = { title: "Page not found · Origami" };

export default function NotFound() {
  return (
    <>
      <Nav />
      <main>
        <section className="download bleed">
          <h2>Page not found</h2>
          <p>
            Go <a href="/">home</a> or read the <a href={links.docs}>docs</a>.
          </p>
        </section>
      </main>
      <Footer />
    </>
  );
}
