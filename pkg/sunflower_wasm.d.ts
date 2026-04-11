/* tslint:disable */
/* eslint-disable */
/**
 * A lightweight summary of a loaded class, safe to return to JavaScript.
 */
export class ClassSummary {
  private constructor();
  free(): void;
  readonly fqn: string;
  readonly kind: string;
  readonly fieldCount: number;
  readonly methodCount: number;
}
/**
 * JavaScript-facing wrapper around the core Sunflower decompiler.
 */
export class SunflowerWasm {
  free(): void;
  /**
   * Creates a new empty decompiler instance.
   */
  constructor();
  /**
   * Loads a single `.class` file from a JavaScript `Uint8Array`.
   * Returns the fully-qualified class name on success.
   */
  loadClass(bytes: Uint8Array): string;
  /**
   * Loads all entries from a JAR byte buffer (`Uint8Array`).
   * Returns a JS Array of fully-qualified class name strings.
   */
  loadJar(bytes: Uint8Array): string[];
  /**
   * Decompiles a class by its fully-qualified name and returns Java source.
   * Results are cached; calling this multiple times is cheap.
   */
  decompile(fqn: string): string;
  /**
   * Decompiles every loaded class and returns a JS object mapping FQN -> source.
   */
  decompileAll(): object;
  /**
   * Decompiles all loaded classes and returns a ZIP archive as a `Uint8Array`.
   */
  decompileAllToZip(): Uint8Array;
  /**
   * Returns a JS Array of all fully-qualified class names currently loaded.
   */
  classNames(): string[];
  /**
   * Returns a JS Array of all resource files currently loaded.
   */
  resourceNames(): string[];
  /**
   * Returns the raw content of a resource file.
   */
  getResource(path: string): Uint8Array | undefined;
  /**
   * Returns true if the given FQN is present in the registry.
   */
  contains(fqn: string): boolean;
  /**
   * Returns a ClassSummary for the given FQN, or null if not found.
   */
  classSummary(fqn: string): ClassSummary | undefined;
}

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
  readonly memory: WebAssembly.Memory;
  readonly __wbg_sunflowerwasm_free: (a: number, b: number) => void;
  readonly sunflowerwasm_new: () => number;
  readonly sunflowerwasm_loadClass: (a: number, b: number, c: number) => [number, number, number, number];
  readonly sunflowerwasm_loadJar: (a: number, b: number, c: number) => [number, number, number, number];
  readonly sunflowerwasm_decompile: (a: number, b: number, c: number) => [number, number, number, number];
  readonly sunflowerwasm_decompileAll: (a: number) => [number, number, number];
  readonly sunflowerwasm_decompileAllToZip: (a: number) => [number, number, number];
  readonly sunflowerwasm_classNames: (a: number) => [number, number];
  readonly sunflowerwasm_resourceNames: (a: number) => [number, number];
  readonly sunflowerwasm_getResource: (a: number, b: number, c: number) => any;
  readonly sunflowerwasm_contains: (a: number, b: number, c: number) => number;
  readonly sunflowerwasm_classSummary: (a: number, b: number, c: number) => number;
  readonly __wbg_classsummary_free: (a: number, b: number) => void;
  readonly classsummary_fqn: (a: number) => [number, number];
  readonly classsummary_kind: (a: number) => [number, number];
  readonly classsummary_fieldCount: (a: number) => number;
  readonly classsummary_methodCount: (a: number) => number;
  readonly __wbindgen_exn_store: (a: number) => void;
  readonly __externref_table_alloc: () => number;
  readonly __wbindgen_export_2: WebAssembly.Table;
  readonly __wbindgen_malloc: (a: number, b: number) => number;
  readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
  readonly __externref_table_dealloc: (a: number) => void;
  readonly __wbindgen_free: (a: number, b: number, c: number) => void;
  readonly __externref_drop_slice: (a: number, b: number) => void;
  readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;
/**
* Instantiates the given `module`, which can either be bytes or
* a precompiled `WebAssembly.Module`.
*
* @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
*
* @returns {InitOutput}
*/
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
* If `module_or_path` is {RequestInfo} or {URL}, makes a request and
* for everything else, calls `WebAssembly.instantiate` directly.
*
* @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
*
* @returns {Promise<InitOutput>}
*/
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
