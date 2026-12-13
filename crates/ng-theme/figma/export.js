// SPDX-License-Identifier: LicenseRef-NotchGlow
// Figma değişken dökümü (V-01..V-05). Salt okuma; Figma'da hiçbir şeyi değiştirmez.
//
// Kullanım: Figma MCP `use_figma` aracıyla (veya bir geliştirme eklentisinde) çalıştırılır.
// Dönen `collections` dizisi `tokens/figma-variables.json` içindeki `collections` alanına
// yazılır; ardından `cargo run -p ng-tokens` Rust sabitlerini yeniden üretir.
//
// Alias'lar kimlik yerine `{ "alias": { "collection": ..., "name": ... } }` olarak yazılır:
// kimlikler dosyaya özeldir, ad + koleksiyon kararlıdır. Sayılar 4 ondalığa yuvarlanır.
const ORDER = ["Tema", "Ton", "Şekil", "Hareket", "Ölçü"];

const cols = await figma.variables.getLocalVariableCollectionsAsync();
const colById = new Map(cols.map((c) => [c.id, c]));
const r4 = (x) => Math.round(x * 10000) / 10000;

async function encode(v) {
  if (v && typeof v === "object" && v.type === "VARIABLE_ALIAS") {
    const t = await figma.variables.getVariableByIdAsync(v.id);
    if (!t) return { alias: { collection: null, name: null, missing: v.id } };
    return { alias: { collection: colById.get(t.variableCollectionId).name, name: t.name } };
  }
  if (v && typeof v === "object" && "r" in v) {
    return { color: [r4(v.r), r4(v.g), r4(v.b), r4("a" in v ? v.a : 1)] };
  }
  if (typeof v === "number") return { number: r4(v) };
  if (typeof v === "string") return { string: v };
  if (typeof v === "boolean") return { bool: v };
  return { unknown: String(v) };
}

const out = [];
for (const name of ORDER) {
  const col = cols.find((c) => c.name === name);
  if (!col) throw new Error("koleksiyon yok: " + name);
  const variables = [];
  for (const id of col.variableIds) {
    const v = await figma.variables.getVariableByIdAsync(id);
    const values = {};
    for (const m of col.modes) values[m.name] = await encode(v.valuesByMode[m.modeId]);
    variables.push({ name: v.name, type: v.resolvedType, description: v.description || "", values });
  }
  variables.sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0));
  out.push({ name: col.name, modes: col.modes.map((m) => m.name), variables });
}
return { bytes: JSON.stringify(out).length, collections: out };
