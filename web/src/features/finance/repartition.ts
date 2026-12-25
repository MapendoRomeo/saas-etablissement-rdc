/**
 * Partage un montant entier en `nombre` parts égales à une unité près ; les
 * premières reçoivent l'unité restante. La somme des parts égale le montant.
 */
export function repartirEgalement(montant: number, nombre: number): number[] {
  if (nombre < 1) return [];
  const part = Math.floor(montant / nombre);
  const reste = montant - part * nombre;
  return Array.from({ length: nombre }, (_, rang) =>
    rang < reste ? part + 1 : part,
  );
}
