const precedence: Record<string, number> = { '+': 1, '-': 1, '*': 2, '/': 2, '**': 3 };

/** Evaluates numeric score arithmetic, including signed scientific notation and right-associative powers. */
export function evaluateScoreExpression(source: string): number | null {
  const tokens = source.match(/(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?|\*\*|\S/g) ?? [];
  let index = 0;

  function expression(minPrecedence: number): number {
    const token = tokens[index++];
    let left: number;
    if (token === '+' || token === '-') {
      const operand = expression(3);
      left = token === '-' ? -operand : operand;
    } else if (token === '(') {
      left = expression(1);
      if (tokens[index++] !== ')') throw new SyntaxError('Expected closing parenthesis');
    } else {
      left = Number(token);
      if (Number.isNaN(left)) throw new SyntaxError('Expected number');
    }

    while (index < tokens.length) {
      const operator = tokens[index];
      const level = precedence[operator] ?? 0;
      if (level < minPrecedence) break;
      index++;
      const right = expression(operator === '**' ? level : level + 1);
      switch (operator) {
        case '+':
          left += right;
          break;
        case '-':
          left -= right;
          break;
        case '*':
          left *= right;
          break;
        case '/':
          left /= right;
          break;
        case '**':
          left **= right;
          break;
      }
    }
    return left;
  }

  try {
    const result = expression(1);
    return index === tokens.length && Number.isFinite(result) ? result : null;
  } catch (error) {
    if (error instanceof SyntaxError || error instanceof RangeError) return null;
    throw error;
  }
}
