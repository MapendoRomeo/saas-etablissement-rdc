import type { Metadata } from "next";
import { EcranCaisse } from "@/features/cash/caisse";

export const metadata: Metadata = {
  title: "Caisse",
  description: "Ouverture, situation et clôture des caisses.",
};

export default function Page() {
  return <EcranCaisse />;
}
