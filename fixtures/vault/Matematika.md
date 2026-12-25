# Matematika

Inline vzorec $E = mc^2$ a zlomek $\frac{a}{b}$ v textu. Cena 5 $ a 10 $ není vzorec.

Blokový vzorec:

$$
\int_0^\infty e^{-x^2} \, dx = \frac{\sqrt{\pi}}{2}
$$

Matice:

$$
\begin{pmatrix}
a & b \\
c & d
\end{pmatrix}
$$

Zarovnané rovnice:

$$
\begin{aligned}
f(x) &= (x + 1)^2 \\
     &= x^2 + 2x + 1
\end{aligned}
$$

Blok `$$…$$` se vysází přímo v aplikaci. Zdroj se ukáže, když je v bloku kurzor.
Inline `$…$` se vloží do řádku textu a na řádku s kurzorem se ukáže zdroj.

Text, operátory a symboly: $\text{pro každé } x \in A \cap B$, $\langle x, y \rangle$,
$\operatorname{rank} A \neq 0$, $\mathscr{L}$, $\lVert v \rVert$ a $a \oplus b \otimes c$.

$$
\frac{\partial f}{\partial x} = \begin{cases}
\hbar & \text{když } x > 0 \\
\sqrt[3]{x} & \text{jinak}
\end{cases}
$$

$$
\begin{gather*}
a \not= b \\
\boxed{A \xrightarrow{f} B}
\end{gather*}
$$

Tabulka s čarami (`array`), barvy, kroužek nad písmenem (`\mathring`) a vlastní mezera (`\hspace`):

$$
\begin{array}{c|cc}
\times & 1 & 2 \\
\hline
1 & 1 & 2 \\
2 & 2 & 4
\end{array}
$$

$$
\textcolor{red}{x} + \colorbox{yellow}{$y$} \hspace{1cm} \mathring{A} = 2\frac{1}{3}
$$

Barva nemění mezery a text na barevném podkladu je čitelný i v tmavém tématu:

$$
a \textcolor{violet}{=} b + \colorbox{yellow}{žlutá} + \colorbox{navy}{modrá} + \mathbf{x + y}
$$

Sloupce bez mezer (`@{}`), svislá čára v matici (`\vline`) a součet přes dva řádky (`subarray`):

$$
\begin{array}{@{}r@{\;=\;}l@{}}
a & b \\
c + d & e
\end{array}
\qquad
\begin{pmatrix}
1 & 0 & \vline & x \\
0 & 1 & \vline & y
\end{pmatrix}
\qquad
\sum_{\begin{subarray}{l} i < n \\ j < m \end{subarray}} a_{ij}
$$

Dlouhá rovnice (`multline`), text mezi řádky (`\intertext`) a starší `eqnarray`:

$$
\begin{multline}
a + b + c + d \\
+ e + f \\
+ g + h
\end{multline}
$$

$$
\begin{align}
a &= b + c \\
\intertext{a protože $c > 0$, platí}
a &> b
\end{align}
$$

$$
\begin{eqnarray}
x &=& y + z \\
  &=& 3
\end{eqnarray}
$$

Vlastní příkaz s výchozí hodnotou a vlastní operátor:

$$
\newcommand{\norma}[2][2]{\lVert #2 \rVert_{#1}}
\DeclareMathOperator{\stopa}{tr}
\norma{x} \le \norma[1]{x}, \quad \stopa A = \sum_i a_{ii}, \quad \argmax_x f(x)
$$

Třídy symbolů, posuny a šipky: $a \mathrel{R} b$, $a \raisebox{2pt}{b} c$, $\sout{abc}$, $\varGamma$,
$a \xhookrightarrow{f} b$ a $n \brack k$.

Písmena s háčky a uvozovky: $\text{ďábel, ťuká, „příliš žluťoučký“}$, $\textbf{tučně: kůň}$
a $\textit{kurzívou: kůň}$.
