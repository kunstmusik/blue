// Split only at the call's top level; arguments can contain Csound expressions
// and quoted bus names with commas or comment characters.
export function parseBlueMixerOut(line: string): {
  args: string[];
  comment: string;
} {
  return parseOutputArguments(line.trim().slice('blueMixerOut'.length));
}

export function parseOutputArguments(text: string): { args: string[]; comment: string } {
  let quoted = false;
  let escaped = false;
  let depth = 0;
  let outerEnd = -1;
  let commentStart = text.length;
  for (let i = 0; i < text.length; i++) {
    const char = text[i];
    if (quoted) {
      if (escaped) escaped = false;
      else if (char === '\\') escaped = true;
      else if (char === '"') quoted = false;
    } else if (char === '"') quoted = true;
    else if (char === ';' || (char === '/' && text[i + 1] === '/')) {
      commentStart = i;
      break;
    } else if (char === '(') depth++;
    else if (char === ')') {
      depth--;
      if (depth === 0 && outerEnd < 0) outerEnd = i;
    }
  }

  let argsText = text.slice(0, commentStart);
  const trimmed = argsText.trim();
  const leading = argsText.indexOf('(');
  const parenthesized = trimmed.startsWith('(') && outerEnd === leading + trimmed.length - 1;
  if (parenthesized) argsText = trimmed.slice(1, -1);

  const args: string[] = [];
  quoted = false;
  escaped = false;
  depth = 0;
  let start = 0;
  for (let i = 0; i < argsText.length; i++) {
    const char = argsText[i];
    if (quoted) {
      if (escaped) escaped = false;
      else if (char === '\\') escaped = true;
      else if (char === '"') quoted = false;
    } else if (char === '"') quoted = true;
    else if (char === '(' || char === '[' || char === '{') depth++;
    else if (char === ')' || char === ']' || char === '}') depth--;
    else if (char === ',' && depth === 0) {
      args.push(argsText.slice(start, i));
      start = i + 1;
    }
  }
  args.push(argsText.slice(start));
  return { args, comment: text.slice(commentStart) };
}
