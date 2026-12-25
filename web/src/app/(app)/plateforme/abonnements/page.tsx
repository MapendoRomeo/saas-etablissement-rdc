import type { Metadata } from "next";
import { EcranAbonnements } from "@/features/abonnements/abonnements";

export const metadata: Metadata = {
  title: "Abonnements",
  description: "Abonnements des établissements, échéances et alertes.",
};

export default function Page() {
  return <EcranAbonnements />;
}
