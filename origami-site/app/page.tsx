import type { Metadata } from "next";
import { Download } from "@/components/download";
import { Features } from "@/components/features";
import { Footer } from "@/components/footer";
import { Hero } from "@/components/hero";
import { Nav } from "@/components/nav";
import { OneFile } from "@/components/one-file";
import { Shipped } from "@/components/shipped";

export const metadata: Metadata = { alternates: { canonical: "/" } };

export default function Home() {
  return (
    <>
      <Nav />
      <main>
        <Hero />
        <OneFile />
        <Features />
        <Shipped />
        <Download />
      </main>
      <Footer />
    </>
  );
}
