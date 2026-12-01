import type { ManagedMod } from "@/commands/bindings";

export function mergeModOrder(
  library: ManagedMod[],
  visible: ManagedMod[],
  ordered: ManagedMod[],
): ManagedMod[] {
  const current = new Map(library.map((m) => [m.key, m]));
  const members = new Set(visible.map((m) => m.key));
  const order = ordered.map((m) => m.key);
  if (
    order.length !== members.size ||
    new Set(order).size !== members.size ||
    order.some((key) => !members.has(key) || !current.has(key))
  )
    return library;
  let index = 0;
  return library.map((m) =>
    members.has(m.key) ? (current.get(order[index++]) ?? m) : m,
  );
}
