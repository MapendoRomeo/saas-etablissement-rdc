import type { Metadata } from "next";
import { EcranTaux } from "@/features/finance/taux-change";

export const metadata: Metadata = {
  title: "Taux de change",
  description: "Saisie, validation et historique du taux entre le dollar et le franc.",
};

export default function Page() {
  return <EcranTaux />;
}
