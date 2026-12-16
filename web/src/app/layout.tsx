import type { Metadata, Viewport } from "next";
import type { ReactNode } from "react";

import "./globals.css";
import { Providers } from "./providers";

export const metadata: Metadata = {
  title: "Coffre de trésorerie tokenisée : Solidity, Rust, Next.js",
  description:
    "Projet personnel de démonstration sur réseau de test : coffre ERC-4626 avec liste blanche KYC, timelock, indexeur Rust et tableau de bord Next.js.",
};

export const viewport: Viewport = { width: "device-width", initialScale: 1, themeColor: "#0b1626" };

export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    <html lang="fr">
      <body>
        <Providers>{children}</Providers>
      </body>
    </html>
  );
}
