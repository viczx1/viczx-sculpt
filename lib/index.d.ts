export type WasmSource =
  | WebAssembly.Module
  | WebAssembly.Instance
  | ViczxSculptEngine
  | ArrayBuffer
  | ArrayBufferView
  | Response
  | URL
  | string
  | Promise<
      | WebAssembly.Module
      | WebAssembly.Instance
      | ViczxSculptEngine
      | ArrayBuffer
      | ArrayBufferView
      | Response
      | URL
      | string
    >;

export type ViczxSculptDialect = "pipe" | "viczx-sculpt-pipe" | "a" | "default" | "compact" | "dsl" | "viczx-sculpt-dsl" | "b";
export type ViczxSculptUnit = "m" | "cm" | "mm" | "um" | "in" | "ft";
export type ViczxSculptExportFormat = "glb" | "step" | "stp" | "3mf" | "stl" | "obj" | "svg" | "png";
export type ViczxSculptView = "quad" | "front" | "back" | "right" | "left" | "top" | "iso";
export type ViczxSculptRenderView = ViczxSculptView;

export interface ViczxSculptSyncStatus {
  rev: number;
  stale_render: boolean;
  stale_export: boolean;
  parts: number;
  last_part: string | null;
  text: string;
  consumed_helpers?: string[];
}

export interface ViczxSculptLintFinding {
  severity: "warn" | "info";
  code: string;
  part: string;
  message: string;
}

export interface ViczxSculptPartContact {
  a: string;
  b: string;
  kind: "Intersecting" | "FlushContact" | "NearGap" | "Disjoint";
  min_distance: number;
}

export interface ViczxSculptLintReport {
  clean: boolean;
  findings: ViczxSculptLintFinding[];
  contacts: ViczxSculptPartContact[];
  text: string;
  critique: string | null;
}

export interface ViczxSculptInvariants {
  verts: number;
  edges: number;
  faces: number;
  tris: number;
  watertight: boolean;
  non_manifold_edges: number;
  boundary_edges: number;
  euler: number;
  genus: number;
  consistent_winding: boolean;
  degenerate_faces: number;
  nan_verts: number;
  components: number;
  signed_volume: number;
  volume: number;
  surface_area: number;
  bbox_min: [number, number, number];
  bbox_max: [number, number, number];
  size: [number, number, number];
  tags: Record<string, number>;
}

export interface ViczxSculptPlanarRegion {
  orientation: string;
  normal: [number, number, number];
  offset: number;
  area: number;
  centroid: [number, number, number];
  bbox_min: [number, number, number];
  bbox_max: [number, number, number];
  span: [number, number, number];
  face_count: number;
}

export interface ViczxSculptCylindricalFeature {
  kind: "bore" | "boss" | string;
  axis_label: string;
  axis: [number, number, number];
  center: [number, number, number];
  radius: number;
  diameter: number;
  height: number;
  arc_deg: number;
  face_count: number;
}

export interface ViczxSculptWallThickness {
  min: number;
  median: number;
  samples: number;
}

export interface ViczxSculptMeshFeatures {
  bbox_min: [number, number, number];
  bbox_max: [number, number, number];
  size: [number, number, number];
  center: [number, number, number];
  surface_area: number;
  symmetry: [boolean, boolean, boolean];
  wall_thickness: ViczxSculptWallThickness | null;
  planes: ViczxSculptPlanarRegion[];
  cylinders: ViczxSculptCylindricalFeature[];
}

export interface ViczxSculptFeaturesResult {
  part: string;
  unit: ViczxSculptUnit | string;
  text: string;
  features: ViczxSculptMeshFeatures;
}

export interface ViczxSculptObservation {
  ok: boolean;
  elapsed_ms: number;
  parts: Record<string, ViczxSculptInvariants>;
  diff: string;
  warnings: string[];
  text: string;
}

export interface Loadviczx-sculptOptions {
  /** Create a fresh WebAssembly.Instance instead of reusing the cached engine. */
  fresh?: boolean;
}

export interface SessionEvalOptions {
  /** Modeling notation: `"pipe"` (default) or `"compact"`. */
  dialect?: ViczxSculptDialect;
  /** Roll back automatically if strict manifold/invariant checks fail (default `true`). */
  strict?: boolean;
  /** Model unit (`m|cm|mm|um|in|ft`; defaults to current scene unit / `"m"`). */
  unit?: ViczxSculptUnit | string;
}

export interface EvalOptions extends SessionEvalOptions {
  /** Optional WASM module/bytes/Response/URL for edge & browser runtimes. */
  wasm?: WasmSource;
}

export interface ExportOptions extends EvalOptions {
  /** Named part to export (defaults to the last assigned part). */
  part?: string;
  /** Combine/export all named scene parts instead of only the last part (`.glb`, `.png`, `.svg`). */
  scene?: boolean;
  /** Render resolution in pixels for PNG exports (default `512`). */
  size?: number;
  /** Camera view for PNG renders (`quad|front|back|right|left|top|iso`, default `"quad"`). */
  view?: ViczxSculptRenderView | string;
}

export interface EngineSpecOptions {
  dialect?: ViczxSculptDialect;
  gbnf?: boolean;
}

export interface SpecOptions extends EngineSpecOptions {
  /** Optional WASM module/bytes/Response/URL for edge & browser runtimes. */
  wasm?: WasmSource;
}

export interface TopicOptions {
  /** Optional WASM module/bytes/Response/URL for edge & browser runtimes. */
  wasm?: WasmSource;
}

/** Stateful transactional modeling session backed by the WASM engine. */
export class ViczxSculptSession {
  /** Set the session model unit (`m`, `cm`, `mm`, `um`, `in`, `ft`). */
  setUnit(unit: ViczxSculptUnit | string): string;
  /** Attach an in-memory binary asset (`.glb`, `.obj`, `.stl`) for `load("name")` calls in WASM. */
  insertAsset(name: string, bytes: Uint8Array): string;
  /** Evaluate a modeling script transactionally and return invariants + diff. */
  eval(code: string, opts?: SessionEvalOptions): ViczxSculptObservation;
  /** Inspect current scene invariants without mutating state. */
  inspect(): ViczxSculptObservation;
  /** Inspect a single named part's invariants, tags, and sync status. */
  inspectPart(part: string): string;
  /** Return revision & render/export staleness status. */
  syncStatus(): ViczxSculptSyncStatus;
  /** Run deterministic Layer A geometric craftsmanship lint & assembly contact graph. */
  lint(opts?: { includeRawBox?: boolean }): ViczxSculptLintReport;
  /** Copy-on-write snapshot control: `checkpoint`, `rollback`, `undo`, or `reset`. */
  tx(action: "checkpoint" | "rollback" | "undo" | "reset", tag?: string): string;
  /** Export a part to `.glb`, `.step`, `.3mf`, `.stl`, `.obj`, `.svg`, or `.png` bytes. */
  exportBytes(format: ViczxSculptExportFormat, opts?: { part?: string; size?: number; view?: ViczxSculptRenderView | string }): Uint8Array;
  /** Export all named scene parts as bytes (`.glb` default; also `.obj`, `.3mf`, `.stl`, `.step`, `.svg`, `.png`). */
  exportSceneBytes(format?: ViczxSculptExportFormat): Uint8Array;
  /** Render a studio PNG preview (`quad|front|back|right|left|top|iso`) of all named scene parts combined. */
  exportScenePngBytes(size?: number, view?: ViczxSculptView | string): Uint8Array;
  /** Render a named view (`quad|front|back|right|left|top|iso`) PNG for a part or the full scene. */
  exportViewPngBytes(opts?: {
    part?: string;
    size?: number;
    view?: ViczxSculptView | string;
    scene?: boolean;
    markRendered?: boolean;
  }): Uint8Array;
  /** Record that the current scene revision has been visually rendered (e.g. after writing a PNG). */
  markRendered(): void;
  /** Render a 1200x900 dimensioned SVG blueprint of all named scene parts combined. */
  exportSceneSvg(): string;
  /** Compute topological & spatial invariants for the current or named part. */
  invariants(part?: string): ViczxSculptInvariants;
  /** Compile (lazily cached) geometric features (planes, bores/bosses, symmetry, wall thickness). */
  features(part?: string): ViczxSculptFeaturesResult;
  /** Release this session's memory from the WASM heap. */
  free(): void;
}

/** Loaded viczx-sculpt WebAssembly engine instance. */
export class ViczxSculptEngine {
  constructor(instance: WebAssembly.Instance);
  /** Return the compact language reference or formal GBNF grammar. */
  spec(opts?: EngineSpecOptions): string;
  /** Return an on-demand domain spec (`deform|curves|uv|remesh|scene`). */
  specTopic(topic: string): string;
  /** Create a new stateful modeling session. */
  createSession(): ViczxSculptSession;
}

/** Load and instantiate the viczx-sculpt WASM engine (cached by default). */
export function loadviczx-sculpt(wasmSource?: WasmSource, opts?: Loadviczx-sculptOptions): Promise<ViczxSculptEngine>;
/** One-shot helper: evaluate a script and return the parsed Observation. */
export function evalPipe(code: string, opts?: EvalOptions): Promise<ViczxSculptObservation>;
/** One-shot helper: evaluate a script and export binary bytes. */
export function exportMesh(
  code: string,
  format?: ViczxSculptExportFormat,
  opts?: ExportOptions
): Promise<Uint8Array>;
/** One-shot helper: evaluate a script and render a 4-view studio PNG. */
export function renderPng(code: string, size?: number, opts?: ExportOptions): Promise<Uint8Array>;
/** One-shot helper: evaluate a script and render a 1200x900 dimensioned SVG blueprint string. */
export function drawSvg(code: string, opts?: ExportOptions): Promise<string>;
/** Return the compact language reference or formal GBNF grammar. */
export function getSpec(opts?: SpecOptions): Promise<string>;
/** Return an on-demand domain spec (`deform|curves|uv|remesh|scene`). */
export function getSpecTopic(topic: string, opts?: TopicOptions): Promise<string>;
