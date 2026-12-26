import type { Metadata } from "next";
import { EcranMonService } from "@/features/personnel/mon-service";

export const metadata: Metadata = {
  title: "Mon service",
  description: "Vos classes, vos cours, vos heures et vos remplacements.",
};

export default function Page() {
  return <EcranMonService />;
}
