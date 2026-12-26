import { relayerReponse } from "@/features/demandes/relais";

/** Réponse à une mise en attente, par le jeton reçu par e-mail (UC-SAS-002, A1). */
export async function POST(
  request: Request,
  { params }: { params: Promise<{ token: string }> },
): Promise<Response> {
  return relayerReponse(request, (await params).token);
}
