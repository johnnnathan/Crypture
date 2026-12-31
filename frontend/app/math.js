// Typesets $...$ and $$...$$ inside an element with KaTeX.
//
// KaTeX is loaded by plain <script> tags in the page. If it is missing, the text
// stays as written so that a lesson never fails to open because of its formulas.
const OPTIONS = {
  delimiters: [
    { left: '$$', right: '$$', display: true },
    { left: '$', right: '$', display: false },
  ],
  throwOnError: false,
};

export function renderMath(element) {
  if (element && typeof window.renderMathInElement === 'function') {
    window.renderMathInElement(element, OPTIONS);
  }
}
