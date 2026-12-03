import { getQuickJS, getQuickJSSync, shouldInterruptAfterDeadline } from 'quickjs-emscripten';
import type { QuickJSContext } from 'quickjs-emscripten';
import { CompileData } from './compile-data';

const JAVASCRIPT_COMPILE_STATE_KEY = '__blue_javascript_runtime_context__';
const JAVASCRIPT_SESSION_KEY = '__blue_javascript_session__';
const JAVASCRIPT_RUNTIME_INIT_MESSAGE =
  'QuickJS is not initialized. Await initializeJavaScriptRuntime() before generating score from JavaScriptObject.';

const SCRIPT_TIMEOUT_MS = 15_000;
const SCRIPT_MEMORY_LIMIT = 64 * 1024 * 1024;

function createScriptContext(): QuickJSContext {
  const context = getQuickJSSync().newContext();
  context.runtime.setMemoryLimit(SCRIPT_MEMORY_LIMIT);
  return context;
}

export function readJavaScriptStringResult(context: QuickJSContext, name: string): string {
  const handle = context.getProp(context.global, name);
  try {
    return String(context.dump(handle) ?? '');
  } finally {
    handle.dispose();
  }
}

/** Owns a reusable QuickJS context so related on-load and compilation scripts can share definitions. */
export class JavaScriptSession {
  private _context: QuickJSContext | null;
  private evaluating = false;

  /** Creates a session after {@link initializeJavaScriptRuntime} has resolved. */
  constructor() {
    this._context = createScriptContext();
  }

  /** Borrows the context for low-level host access. Use {@link withExecutionBudget} for script execution. The session owns disposal. */
  getContext(): QuickJSContext {
    if (!this._context) {
      throw new Error('JavaScriptSession has been disposed');
    }
    return this._context;
  }

  /**
   * Runs a synchronous operation on the session's 64 MiB QuickJS runtime with a fresh
   * 15-second interpreter deadline. Nested calls share the outer deadline. The deadline
   * applies to guest code invoked during setup, evaluation and result conversion.
   */
  withExecutionBudget<T>(operation: (context: QuickJSContext) => T): T {
    const context = this.getContext();
    if (this.evaluating) return operation(context);
    const deadline = Date.now() + SCRIPT_TIMEOUT_MS;
    context.runtime.setInterruptHandler(shouldInterruptAfterDeadline(deadline));
    this.evaluating = true;
    try {
      return operation(context);
    } finally {
      this.evaluating = false;
      context.runtime.removeInterruptHandler();
    }
  }

  /** Replaces the context with an empty one, discarding definitions and invalidating previous handles. */
  reinitialize(): void {
    if (this._context) {
      this._context.dispose();
    }
    this._context = createScriptContext();
  }

  /** Releases the current context. Repeated calls are safe. */
  dispose(): void {
    if (this._context) {
      this._context.dispose();
      this._context = null;
    }
  }

  /** Reports whether this session currently has no context. */
  isDisposed(): boolean {
    return this._context === null;
  }
}

/** Supplies a caller-owned QuickJS session for a compilation. */
export function setJavaScriptSession(compileData: CompileData, session: JavaScriptSession): void {
  compileData.setCompilationVariable(JAVASCRIPT_SESSION_KEY, session);
}

/** Returns the caller-owned session attached to a compilation, if one was supplied. */
export function getJavaScriptSession(compileData: CompileData): JavaScriptSession | undefined {
  const val = compileData.getCompilationVariable(JAVASCRIPT_SESSION_KEY);
  return val instanceof JavaScriptSession ? val : undefined;
}

/** Loads QuickJS before the first script-backed operation. Await this before constructing a session. */
export async function initializeJavaScriptRuntime(): Promise<void> {
  await getQuickJS();
}

/** Tests whether QuickJS is available for synchronous use without starting initialization. */
export function isJavaScriptRuntimeInitialized(): boolean {
  try {
    getQuickJSSync();
    return true;
  } catch {
    return false;
  }
}

export function getCompileJavaScriptSession(compileData: CompileData): JavaScriptSession {
  const supplied = getJavaScriptSession(compileData);
  if (supplied) return supplied;

  const existing = compileData.getCompilationVariable(JAVASCRIPT_COMPILE_STATE_KEY);
  if (existing instanceof JavaScriptSession) return existing;
  if (!isJavaScriptRuntimeInitialized()) throw new Error(JAVASCRIPT_RUNTIME_INIT_MESSAGE);

  const session = new JavaScriptSession();
  compileData.setCompilationVariable(JAVASCRIPT_COMPILE_STATE_KEY, session);
  return session;
}

/** Releases the implicit QuickJS context for a compilation. A caller-supplied session is left to its owner. */
export function disposeJavaScriptCompileState(compileData: CompileData): void {
  const session = compileData.getCompilationVariable(JAVASCRIPT_COMPILE_STATE_KEY);
  if (session instanceof JavaScriptSession) {
    compileData.clearCompilationVariable(JAVASCRIPT_COMPILE_STATE_KEY);
    session.dispose();
  }
}
