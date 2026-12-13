// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Figma değişken dökümü → `ng-theme` Rust sabitleri (V-01..V-05, ADR 0009).
//!
//! Girdi `crates/ng-theme/tokens/figma-variables.json` (Figma'dan `figma/export.js` ile
//! alınır). Çıktı `crates/ng-theme/src/generated.rs`: depoya girer, `ng-theme`'in kayma
//! testi bu fonksiyonun çıktısıyla bayt bayt karşılaştırır.
//!
//! Kurallar:
//! - Alias'lar her Tema × Ton × Şekil birleşimi için çözülür. Çözülmemiş veya döngüsel alias
//!   hata verir.
//! - Bir token'ın tablo türü, değerini etkileyen koleksiyonlardan çıkar: Tema'daki bir renk
//!   Ton ilkeline bağlıysa `ByThemeTone<Color>` olur (değerler tesadüfen eşit olsa bile).
//! - Ad kuralı: `/` modül yoludur; son parça sabittir. `-`, boşluk ve Türkçe harfler ASCII
//!   SCREAMING_SNAKE'e çevrilir (`color/focus-ring` → `color::FOCUS_RING`). Rakamla başlayan
//!   sabite üst parçanın adı önek olur (`space/1` → `space::SPACE_1`). Anahtar kelime modüller
//!   ham tanımlayıcı olur (`type/11` → `r#type::TYPE_11`).
//! - Ton koleksiyonu ilkeldir; yalnızca `win/` (temadan bağımsız roller) doğrudan dışa
//!   aktarılır. Hiçbir yerden kullanılmayan Ton değişkeni hata verir; böylece hiçbir değer
//!   sessizce düşmez.
//! - `doc/` değişkenleri yalnızca Figma belge çerçeveleri içindir; üretilmez.
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};

use serde::Deserialize;
use serde_json::Value;

/// Tema koleksiyonunun modları; `ng_theme::Theme` sırasıyla aynıdır.
pub const THEME_MODES: [&str; 5] = [
    "Liquid Glass",
    "Material You",
    "Buzlu Cam",
    "Düz",
    "Yüksek Kontrast",
];
/// Ton koleksiyonunun modları; `ng_theme::Tone` sırasıyla aynıdır.
pub const TONE_MODES: [&str; 2] = ["Koyu", "Açık"];
/// Şekil koleksiyonunun modları; `ng_theme::Shape` sırasıyla aynıdır.
pub const SHAPE_MODES: [&str; 2] = ["Notch", "Yüzen Ada"];

const COL_THEME: &str = "Tema";
const COL_TONE: &str = "Ton";
const COL_SHAPE: &str = "Şekil";
const COL_MOTION: &str = "Hareket";
const COL_MEASURE: &str = "Ölçü";
const COLLECTION_ORDER: [&str; 5] = [COL_THEME, COL_TONE, COL_SHAPE, COL_MOTION, COL_MEASURE];

/// Ton koleksiyonundan doğrudan dışa aktarılan önekler.
const TONE_EXPORT_PREFIXES: &[&str] = &["win/"];
/// Hiç üretilmeyen önekler (Figma belge çerçeveleri).
const SKIP_PREFIXES: &[&str] = &["doc/"];

const AXIS_THEME: u8 = 1;
const AXIS_TONE: u8 = 2;
const AXIS_SHAPE: u8 = 4;

/// Üretim hatası; mesaj Türkçe ve değişken adını içerir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

fn err<T>(msg: impl Into<String>) -> Result<T, Error> {
    Err(Error(msg.into()))
}

#[derive(Deserialize)]
struct Doc {
    collections: Vec<Collection>,
}

#[derive(Deserialize)]
struct Collection {
    name: String,
    modes: Vec<String>,
    variables: Vec<Var>,
}

#[derive(Deserialize)]
struct Var {
    name: String,
    #[serde(rename = "type")]
    ty: String,
    #[serde(default)]
    description: String,
    values: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Val {
    Color([f64; 4]),
    Num(f64),
    Bool(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ty {
    Color,
    F32,
    Bool,
}

impl Ty {
    fn from_figma(s: &str) -> Option<Self> {
        match s {
            "COLOR" => Some(Ty::Color),
            "FLOAT" => Some(Ty::F32),
            "BOOLEAN" => Some(Ty::Bool),
            _ => None,
        }
    }

    fn rust(self) -> &'static str {
        match self {
            Ty::Color => "Color",
            Ty::F32 => "f32",
            Ty::Bool => "bool",
        }
    }

    fn matches(self, v: &Val) -> bool {
        matches!(
            (self, v),
            (Ty::Color, Val::Color(_)) | (Ty::F32, Val::Num(_)) | (Ty::Bool, Val::Bool(_))
        )
    }
}

#[derive(Debug, Clone, Copy)]
struct Ctx {
    theme: usize,
    tone: usize,
    shape: usize,
}

struct Model<'a> {
    cols: BTreeMap<&'a str, &'a Collection>,
    vars: BTreeMap<(&'a str, &'a str), &'a Var>,
}

fn axis_of(col: &str) -> u8 {
    match col {
        COL_THEME => AXIS_THEME,
        COL_TONE => AXIS_TONE,
        COL_SHAPE => AXIS_SHAPE,
        _ => 0,
    }
}

impl<'a> Model<'a> {
    fn new(doc: &'a Doc) -> Result<Self, Error> {
        let mut cols = BTreeMap::new();
        for c in &doc.collections {
            if !COLLECTION_ORDER.contains(&c.name.as_str()) {
                return err(format!(
                    "bilinmeyen koleksiyon `{}`; üreticiyi güncelleyin",
                    c.name
                ));
            }
            if cols.insert(c.name.as_str(), c).is_some() {
                return err(format!("koleksiyon iki kez var: `{}`", c.name));
            }
        }
        for name in COLLECTION_ORDER {
            let Some(c) = cols.get(name) else {
                return err(format!("koleksiyon eksik: `{name}`"));
            };
            let expected: &[&str] = match name {
                COL_THEME => &THEME_MODES,
                COL_TONE => &TONE_MODES,
                COL_SHAPE => &SHAPE_MODES,
                _ => &[],
            };
            if expected.is_empty() {
                if c.modes.len() != 1 {
                    return err(format!(
                        "`{name}` tek modlu olmalı, {} mod var",
                        c.modes.len()
                    ));
                }
            } else if c.modes != expected {
                return err(format!(
                    "`{name}` modları beklenenden farklı: {:?} (beklenen {expected:?}); \
                     ng_theme enum'unu ve üreticiyi birlikte güncelleyin",
                    c.modes
                ));
            }
        }
        let mut vars = BTreeMap::new();
        for c in &doc.collections {
            for v in &c.variables {
                if vars.insert((c.name.as_str(), v.name.as_str()), v).is_some() {
                    return err(format!("`{}` içinde `{}` iki kez var", c.name, v.name));
                }
            }
        }
        Ok(Self { cols, vars })
    }

    /// Değeri çözer; değeri etkileyen eksenleri (bit maskesi) de döner.
    fn resolve(
        &self,
        col: &str,
        name: &str,
        ctx: Ctx,
        stack: &mut Vec<String>,
        reached: &mut BTreeSet<(String, String)>,
    ) -> Result<(Val, u8), Error> {
        let key = format!("{col}:{name}");
        if stack.contains(&key) {
            stack.push(key);
            return err(format!("döngüsel alias: {}", stack.join(" → ")));
        }
        let Some(var) = self.vars.get(&(col, name)) else {
            return err(format!(
                "çözülmemiş alias: `{col}` koleksiyonunda `{name}` yok (zincir: {})",
                stack.join(" → ")
            ));
        };
        reached.insert((col.to_owned(), name.to_owned()));
        let c = self.cols[col];
        let axis = axis_of(col);
        let mode_idx = match axis {
            AXIS_THEME => ctx.theme,
            AXIS_TONE => ctx.tone,
            AXIS_SHAPE => ctx.shape,
            _ => 0,
        };
        let mode = &c.modes[mode_idx];
        let Some(raw) = var.values.get(mode) else {
            return err(format!("`{col}/{name}` için `{mode}` modunda değer yok"));
        };
        let ty = Ty::from_figma(&var.ty)
            .ok_or_else(|| Error(format!("`{col}/{name}`: desteklenmeyen tür `{}`", var.ty)))?;

        let (val, deps) = if let Some(alias) = raw.get("alias") {
            let target_col = alias.get("collection").and_then(Value::as_str);
            let target = alias.get("name").and_then(Value::as_str);
            let (Some(tc), Some(tn)) = (target_col, target) else {
                return err(format!(
                    "çözülmemiş alias: `{col}/{name}` ({mode}) silinmiş bir değişkene bağlı"
                ));
            };
            stack.push(key);
            let r = self.resolve(tc, tn, ctx, stack, reached)?;
            stack.pop();
            r
        } else {
            (parse_literal(raw, col, name, mode)?, 0)
        };
        if !ty.matches(&val) {
            return err(format!("`{col}/{name}` türü {} ama değeri {val:?}", var.ty));
        }
        Ok((val, deps | axis))
    }
}

fn parse_literal(raw: &Value, col: &str, name: &str, mode: &str) -> Result<Val, Error> {
    let bad = || Error(format!("`{col}/{name}` ({mode}): çözülemeyen değer {raw}"));
    if let Some(arr) = raw.get("color").and_then(Value::as_array) {
        if arr.len() != 4 {
            return Err(bad());
        }
        let mut c = [0.0; 4];
        for (i, x) in arr.iter().enumerate() {
            c[i] = x.as_f64().ok_or_else(bad)?;
        }
        return Ok(Val::Color(c));
    }
    if let Some(n) = raw.get("number").and_then(Value::as_f64) {
        return Ok(Val::Num(n));
    }
    if let Some(b) = raw.get("bool").and_then(Value::as_bool) {
        return Ok(Val::Bool(b));
    }
    Err(bad())
}

#[derive(Debug, Clone, PartialEq)]
enum Table {
    Const(Val),
    Theme([Val; 5]),
    Tone([Val; 2]),
    ThemeTone([[Val; 2]; 5]),
    Shape([Val; 2]),
}

impl Table {
    fn wrapper(&self) -> Option<&'static str> {
        match self {
            Table::Const(_) => None,
            Table::Theme(_) => Some("ByTheme"),
            Table::Tone(_) => Some("ByTone"),
            Table::ThemeTone(_) => Some("ByThemeTone"),
            Table::Shape(_) => Some("ByShape"),
        }
    }

    fn axes_label(&self) -> &'static str {
        match self {
            Table::Const(_) => "sabit",
            Table::Theme(_) => "Tema",
            Table::Tone(_) => "Ton",
            Table::ThemeTone(_) => "Tema × Ton",
            Table::Shape(_) => "Şekil",
        }
    }
}

struct Item {
    module: Vec<String>,
    ident: String,
    figma: String,
    collection: String,
    description: String,
    ty: Ty,
    table: Table,
}

fn exported(col: &str, name: &str) -> bool {
    if SKIP_PREFIXES.iter().any(|p| name.starts_with(p)) {
        return false;
    }
    if col == COL_TONE {
        return TONE_EXPORT_PREFIXES.iter().any(|p| name.starts_with(p));
    }
    true
}

/// Figma JSON dökümünden `generated.rs` metnini üretir. Çıktı yalnızca `\n` içerir.
pub fn generate(json: &str) -> Result<String, Error> {
    let doc: Doc =
        serde_json::from_str(json).map_err(|e| Error(format!("JSON çözümlenemedi: {e}")))?;
    let model = Model::new(&doc)?;
    let mut reached = BTreeSet::new();
    let mut items = Vec::new();

    for col_name in COLLECTION_ORDER {
        let col = model.cols[col_name];
        for var in &col.variables {
            if !exported(col_name, &var.name) {
                continue;
            }
            let ty = Ty::from_figma(&var.ty).ok_or_else(|| {
                Error(format!(
                    "`{col_name}/{}`: desteklenmeyen tür `{}`",
                    var.name, var.ty
                ))
            })?;
            let table = build_table(&model, col_name, &var.name, &mut reached)?;
            let (module, ident) = rust_path(&var.name)?;
            items.push(Item {
                module,
                ident,
                figma: var.name.clone(),
                collection: col_name.to_owned(),
                description: var.description.clone(),
                ty,
                table,
            });
        }
    }

    // Hiçbir değer sessizce düşmesin: her Ton ilkeli bir yerden kullanılmalı.
    let tone = model.cols[COL_TONE];
    for v in &tone.variables {
        if !reached.contains(&(COL_TONE.to_owned(), v.name.clone())) {
            return err(format!(
                "Ton değişkeni `{}` hiçbir yerden kullanılmıyor ve dışa aktarılmıyor",
                v.name
            ));
        }
    }

    let mut seen = BTreeMap::new();
    for it in &items {
        let path = format!("{}::{}", it.module.join("::"), it.ident);
        if let Some(prev) = seen.insert(path.clone(), it.figma.clone()) {
            return err(format!(
                "ad çakışması: `{prev}` ve `{}` aynı Rust yoluna düşüyor (`tokens::{path}`)",
                it.figma
            ));
        }
    }

    Ok(emit(&items))
}

fn build_table(
    model: &Model<'_>,
    col: &str,
    name: &str,
    reached: &mut BTreeSet<(String, String)>,
) -> Result<Table, Error> {
    let mut deps = 0u8;
    let mut grid = [[[Val::Bool(false); 2]; 2]; 5]; // [theme][tone][shape]
    for (t, row) in grid.iter_mut().enumerate() {
        for (n, cell) in row.iter_mut().enumerate() {
            for (s, slot) in cell.iter_mut().enumerate() {
                let ctx = Ctx {
                    theme: t,
                    tone: n,
                    shape: s,
                };
                let (v, d) = model.resolve(col, name, ctx, &mut Vec::new(), reached)?;
                *slot = v;
                deps |= d;
            }
        }
    }
    let g = |t: usize, n: usize, s: usize| grid[t][n][s];
    Ok(match deps {
        0 => Table::Const(g(0, 0, 0)),
        AXIS_THEME => Table::Theme(std::array::from_fn(|t| g(t, 0, 0))),
        AXIS_TONE => Table::Tone(std::array::from_fn(|n| g(0, n, 0))),
        x if x == AXIS_THEME | AXIS_TONE => {
            Table::ThemeTone(std::array::from_fn(|t| std::array::from_fn(|n| g(t, n, 0))))
        }
        AXIS_SHAPE => Table::Shape(std::array::from_fn(|s| g(0, 0, s))),
        _ => {
            return err(format!(
                "`{col}/{name}` desteklenmeyen eksen birleşimine bağlı (Şekil başka eksenle)"
            ));
        }
    })
}

const KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "dyn", "else", "enum", "extern", "false",
    "fn", "for", "gen", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub",
    "ref", "return", "static", "struct", "trait", "true", "try", "type", "unsafe", "use", "where",
    "while", "abstract", "become", "box", "do", "final", "macro", "override", "priv", "typeof",
    "unsized", "virtual", "yield",
];
/// Ham tanımlayıcı olamayan anahtar kelimeler.
const RESERVED: &[&str] = &["crate", "self", "super", "Self"];

fn translit(c: char) -> char {
    match c {
        'ç' => 'c',
        'Ç' => 'C',
        'ğ' => 'g',
        'Ğ' => 'G',
        'ı' => 'i',
        'İ' => 'I',
        'ö' => 'o',
        'Ö' => 'O',
        'ş' => 's',
        'Ş' => 'S',
        'ü' => 'u',
        'Ü' => 'U',
        _ => c,
    }
}

/// Bir ad parçasını alt çizgiyle ayrılmış ASCII sözcüklere çevirir.
fn words(seg: &str) -> Result<Vec<String>, Error> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in seg.chars().map(translit) {
        if c.is_ascii_alphanumeric() {
            cur.push(c);
        } else if c == '-' || c == '_' || c == ' ' || c == '.' {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
        } else {
            return err(format!(
                "ad parçasında desteklenmeyen karakter `{c}`: `{seg}`"
            ));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    if out.is_empty() {
        return err(format!("boş ad parçası: `{seg}`"));
    }
    Ok(out)
}

/// Modül adı: küçük harf snake_case; anahtar kelimeyse `r#` öneki.
pub fn module_ident(seg: &str) -> Result<String, Error> {
    let s = words(seg)?.join("_").to_ascii_lowercase();
    if s.starts_with(|c: char| c.is_ascii_digit()) {
        return err(format!("modül adı rakamla başlayamaz: `{seg}`"));
    }
    if RESERVED.contains(&s.as_str()) {
        return err(format!("modül adı Rust'ta ayrılmış: `{seg}`"));
    }
    Ok(if KEYWORDS.contains(&s.as_str()) {
        format!("r#{s}")
    } else {
        s
    })
}

/// Sabit adı: SCREAMING_SNAKE; rakamla başlıyorsa üst parçanın adı önek olur.
pub fn const_ident(seg: &str, parent: Option<&str>) -> Result<String, Error> {
    let s = words(seg)?.join("_").to_ascii_uppercase();
    if s.starts_with(|c: char| c.is_ascii_digit()) {
        let Some(p) = parent else {
            return err(format!(
                "üst modülü olmayan sabit rakamla başlayamaz: `{seg}`"
            ));
        };
        let p = words(p)?.join("_").to_ascii_uppercase();
        return Ok(format!("{p}_{s}"));
    }
    Ok(s)
}

fn rust_path(figma: &str) -> Result<(Vec<String>, String), Error> {
    let segs: Vec<&str> = figma.split('/').collect();
    let Some((last, mods)) = segs.split_last() else {
        return err(format!("boş ad: `{figma}`"));
    };
    if mods.is_empty() {
        return err(format!(
            "`{figma}` bir gruba bağlı değil; token adları `grup/ad` biçiminde olmalı"
        ));
    }
    let module = mods
        .iter()
        .map(|m| module_ident(m))
        .collect::<Result<Vec<_>, _>>()?;
    let ident = const_ident(last, mods.last().copied())?;
    Ok((module, ident))
}

fn lit_f(x: f64) -> String {
    // Değerler Figma'da 4 ondalığa yuvarlandı; f32'nin en kısa gösterimi bunu korur.
    format!("{:?}", x as f32)
}

fn lit(v: &Val) -> String {
    match v {
        Val::Color([r, g, b, a]) => {
            format!(
                "Color::rgba({}, {}, {}, {})",
                lit_f(*r),
                lit_f(*g),
                lit_f(*b),
                lit_f(*a)
            )
        }
        Val::Num(n) => lit_f(*n),
        Val::Bool(b) => b.to_string(),
    }
}

#[derive(Default)]
struct ModNode {
    items: Vec<usize>,
    children: BTreeMap<String, ModNode>,
}

fn emit(items: &[Item]) -> String {
    let mut root = ModNode::default();
    for (i, it) in items.iter().enumerate() {
        let mut node = &mut root;
        for m in &it.module {
            node = node.children.entry(m.clone()).or_default();
        }
        node.items.push(i);
    }
    let mut out = String::new();
    out.push_str("// SPDX-License-Identifier: LicenseRef-NotchGlow\n");
    out.push_str(
        "// @generated: ng-tokens, crates/ng-theme/tokens/figma-variables.json kaynağından.\n",
    );
    out.push_str("// ELLE DÜZENLEMEYİN. Yeniden üretmek için: cargo run -p ng-tokens\n");
    out.push_str("//\n");
    out.push_str(
        "// Tema token'ları (V-01..V-05). Adlar Figma değişken adlarıyla birebir aynıdır:\n",
    );
    out.push_str("// `color/surface` → `tokens::color::SURFACE` (ADR 0009).\n");
    for (name, child) in &root.children {
        out.push('\n');
        emit_mod(&mut out, name, child, items, 0);
    }
    out
}

fn emit_mod(out: &mut String, name: &str, node: &ModNode, items: &[Item], depth: usize) {
    let ind = "    ".repeat(depth);
    let _ = writeln!(out, "{ind}pub mod {name} {{");
    let inner = "    ".repeat(depth + 1);

    let mut uses = BTreeSet::new();
    for &i in &node.items {
        let it = &items[i];
        if let Some(w) = it.table.wrapper() {
            uses.insert(w);
        }
        if it.ty == Ty::Color {
            uses.insert("Color");
        }
    }
    if !uses.is_empty() {
        let list: Vec<&str> = uses.into_iter().collect();
        let _ = writeln!(out, "{inner}use crate::{{{}}};", list.join(", "));
    }

    let mut sorted: Vec<usize> = node.items.clone();
    sorted.sort_by(|a, b| items[*a].ident.cmp(&items[*b].ident));
    for i in sorted {
        let it = &items[i];
        out.push('\n');
        let _ = writeln!(
            out,
            "{inner}/// `{}` ({}, {})",
            it.figma,
            it.collection,
            it.table.axes_label()
        );
        for line in it.description.lines().filter(|l| !l.trim().is_empty()) {
            let _ = writeln!(out, "{inner}///");
            let _ = writeln!(out, "{inner}/// {}", line.trim());
        }
        emit_item(out, &inner, it);
    }

    for (child_name, child) in &node.children {
        out.push('\n');
        emit_mod(out, child_name, child, items, depth + 1);
    }
    let _ = writeln!(out, "{ind}}}");
}

fn emit_item(out: &mut String, ind: &str, it: &Item) {
    let ty = it.ty.rust();
    let id = &it.ident;
    let row = |vals: &[Val]| vals.iter().map(lit).collect::<Vec<_>>().join(", ");
    match &it.table {
        Table::Const(v) => {
            let _ = writeln!(out, "{ind}pub const {id}: {ty} = {};", lit(v));
        }
        Table::Theme(vs) if it.ty != Ty::Color => {
            let _ = writeln!(
                out,
                "{ind}pub const {id}: ByTheme<{ty}> = ByTheme([{}]);",
                row(vs)
            );
        }
        Table::Theme(vs) => {
            let _ = writeln!(out, "{ind}pub const {id}: ByTheme<{ty}> = ByTheme([");
            for (v, m) in vs.iter().zip(THEME_MODES) {
                let _ = writeln!(out, "{ind}    {}, // {m}", lit(v));
            }
            let _ = writeln!(out, "{ind}]);");
        }
        Table::Tone(vs) => {
            let _ = writeln!(out, "{ind}pub const {id}: ByTone<{ty}> = ByTone([");
            for (v, m) in vs.iter().zip(TONE_MODES) {
                let _ = writeln!(out, "{ind}    {}, // {m}", lit(v));
            }
            let _ = writeln!(out, "{ind}]);");
        }
        Table::ThemeTone(rows) => {
            let _ = writeln!(
                out,
                "{ind}pub const {id}: ByThemeTone<{ty}> = ByThemeTone(["
            );
            for (r, m) in rows.iter().zip(THEME_MODES) {
                let _ = writeln!(out, "{ind}    [{}], // {m}", row(r));
            }
            let _ = writeln!(out, "{ind}]);");
        }
        Table::Shape(vs) => {
            let _ = writeln!(
                out,
                "{ind}pub const {id}: ByShape<{ty}> = ByShape([{}]);",
                row(vs)
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn col(name: &str, modes: &[&str], vars: Value) -> Value {
        json!({ "name": name, "modes": modes, "variables": vars })
    }

    fn var(name: &str, ty: &str, values: Value) -> Value {
        json!({ "name": name, "type": ty, "description": "", "values": values })
    }

    fn alias(c: &str, n: &str) -> Value {
        json!({ "alias": { "collection": c, "name": n } })
    }

    fn all_theme(v: Value) -> Value {
        let mut m = serde_json::Map::new();
        for t in THEME_MODES {
            m.insert(t.to_owned(), v.clone());
        }
        Value::Object(m)
    }

    /// En küçük geçerli belge: Tema `color/surface` → Ton `x/surface`.
    fn doc(extra_tone: Value, extra_measure: Value, theme_surface: Value) -> String {
        let mut tone_vars = vec![var(
            "x/surface",
            "COLOR",
            json!({ "Koyu": { "color": [0, 0, 0, 1] }, "Açık": { "color": [1, 1, 1, 1] } }),
        )];
        if let Value::Array(a) = extra_tone {
            tone_vars.extend(a);
        }
        let mut measure = vec![var("space/1", "FLOAT", json!({ "Değer": { "number": 4 } }))];
        if let Value::Array(a) = extra_measure {
            measure.extend(a);
        }
        json!({ "collections": [
            col("Tema", &THEME_MODES, json!([var("color/surface", "COLOR", theme_surface)])),
            col("Ton", &TONE_MODES, Value::Array(tone_vars)),
            col("Şekil", &SHAPE_MODES, json!([var("shape/margin-top", "FLOAT",
                json!({ "Notch": { "number": 0 }, "Yüzen Ada": { "number": 14 } }))])),
            col("Hareket", &["Değer"], json!([var("spring/stiffness", "FLOAT",
                json!({ "Değer": { "number": 300 } }))])),
            col("Ölçü", &["Değer"], Value::Array(measure)),
        ]})
        .to_string()
    }

    fn ok_doc() -> String {
        doc(json!([]), json!([]), all_theme(alias("Ton", "x/surface")))
    }

    #[test]
    fn generates_expected_shapes() {
        let out = generate(&ok_doc()).unwrap();
        assert!(out.contains("pub const SURFACE: ByThemeTone<Color> = ByThemeTone(["));
        assert!(out.contains("pub const MARGIN_TOP: ByShape<f32> = ByShape([0.0, 14.0]);"));
        assert!(out.contains("pub const STIFFNESS: f32 = 300.0;"));
        assert!(out.contains("pub const SPACE_1: f32 = 4.0;"));
        assert!(!out.contains('\r'));
    }

    #[test]
    fn output_is_deterministic() {
        assert_eq!(generate(&ok_doc()).unwrap(), generate(&ok_doc()).unwrap());
    }

    #[test]
    fn cycle_is_rejected() {
        let tone = json!([
            var(
                "x/a",
                "COLOR",
                json!({ "Koyu": alias("Ton", "x/b"), "Açık": alias("Ton", "x/b") })
            ),
            var(
                "x/b",
                "COLOR",
                json!({ "Koyu": alias("Ton", "x/a"), "Açık": alias("Ton", "x/a") })
            ),
        ]);
        let e = generate(&doc(tone, json!([]), all_theme(alias("Ton", "x/a")))).unwrap_err();
        assert!(e.0.contains("döngüsel alias"), "{e}");
    }

    #[test]
    fn unresolved_alias_is_rejected() {
        let e = generate(&doc(
            json!([]),
            json!([]),
            all_theme(alias("Ton", "yok/surface")),
        ))
        .unwrap_err();
        assert!(e.0.contains("çözülmemiş alias"), "{e}");
    }

    #[test]
    fn deleted_alias_target_is_rejected() {
        let missing = json!({ "alias": { "collection": null, "name": null, "missing": "1:2" } });
        let e = generate(&doc(json!([]), json!([]), all_theme(missing))).unwrap_err();
        assert!(e.0.contains("silinmiş"), "{e}");
    }

    #[test]
    fn unused_tone_primitive_is_rejected() {
        let tone = json!([var(
            "x/unused",
            "COLOR",
            json!({ "Koyu": { "color": [0, 0, 0, 1] }, "Açık": { "color": [0, 0, 0, 1] } })
        )]);
        let e = generate(&doc(tone, json!([]), all_theme(alias("Ton", "x/surface")))).unwrap_err();
        assert!(e.0.contains("x/unused"), "{e}");
    }

    #[test]
    fn name_collision_is_rejected() {
        let m = json!([
            var("space/a-b", "FLOAT", json!({ "Değer": { "number": 1 } })),
            var("space/a b", "FLOAT", json!({ "Değer": { "number": 2 } })),
        ]);
        let e = generate(&doc(json!([]), m, all_theme(alias("Ton", "x/surface")))).unwrap_err();
        assert!(e.0.contains("ad çakışması"), "{e}");
    }

    #[test]
    fn doc_prefix_is_skipped() {
        let m = json!([var(
            "doc/bg",
            "COLOR",
            json!({ "Değer": { "color": [1, 1, 1, 1] } })
        )]);
        let out = generate(&doc(json!([]), m, all_theme(alias("Ton", "x/surface")))).unwrap();
        assert!(!out.contains("doc/bg"));
    }

    #[test]
    fn theme_mode_change_is_rejected() {
        let d = ok_doc().replace("\"Düz\"", "\"Düz2\"");
        let e = generate(&d).unwrap_err();
        assert!(e.0.contains("modları beklenenden farklı"), "{e}");
    }

    #[test]
    fn type_mismatch_is_rejected() {
        let e = generate(&doc(
            json!([]),
            json!([]),
            all_theme(json!({ "number": 3 })),
        ))
        .unwrap_err();
        assert!(e.0.contains("türü COLOR"), "{e}");
    }

    #[test]
    fn identifier_rules() {
        assert_eq!(
            const_ident("focus-ring", Some("color")).unwrap(),
            "FOCUS_RING"
        );
        assert_eq!(const_ident("1", Some("space")).unwrap(), "SPACE_1");
        assert_eq!(const_ident("Özel çizgi", None).unwrap(), "OZEL_CIZGI");
        assert_eq!(module_ident("type").unwrap(), "r#type");
        assert_eq!(module_ident("Ölçü").unwrap(), "olcu");
        assert!(module_ident("self").is_err());
        assert!(const_ident("a+b", None).is_err());
    }
}
