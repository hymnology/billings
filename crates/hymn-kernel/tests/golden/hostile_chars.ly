\version "2.24.0"
#(set-default-paper-size "a4")
#(set-global-staff-size 16)

\header {
  title = "Grace: \"so\" \\sweet\\ #1"
  poet = "O'Brien & \"Co.\" \\x (1725–1807)"
  composer = "Carl G. Gläser (1784–1829)"
  arranger = "arr. Lowell Mason (1792–1872)"
  meter = "AZMON  CM"
  tagline = ##f
}

global = {
  \key g \major
  \time 4/4
  \set Score.autoBeaming = ##f
  \set Score.forbidBreakBetweenBarLines = ##f
  \override Score.NonMusicalPaperColumn.line-break-permission = ##f
}

soprano = {
    d''4 b'4 a'4 g'4 b'4 d''4 c''4 b'2
    a'4 b'4 c''4 a'4 a'4 g'2 \break
    b'4 d''4 d''4 c''4 b'4 a'4 b'4 g'2
    a'4 b'4 a'4 d''4 d'4 g'2
    \bar "|."
}

alto = {
    d'4 d'4 d'4 d'4 d'4 d'4 e'4 d'2
    d'4 d'4 e'4 fis'4 fis'4 d'2
    d'4 d'4 g'4 g'4 g'4 fis'4 g'4 d'2
    d'4 d'4 d'4 d'4 fis'4 g'2
    \bar "|."
}

tenor = {
    b4 g4 a4 b4 d'4 b4 a4 g2
    d'4 d'4 c'4 c'4 d'4 b2
    g4 b4 b4 a4 g4 d'4 d'4 b2
    a4 g4 a4 d'4 d'4 b2
    \bar "|."
}

bass = {
    g4 d4 d4 g,4 g4 d4 a,4 d2
    d4 g,4 a,4 d4 d4 g,2
    g4 g4 d4 a,4 b,4 d4 g,4 d2
    d4 d4 d4 a,4 d4 g,2
    \bar "|."
}

verseA = \lyricmode { A -- maz -- ing "sound," how sweet the sound That saved a wretch like me I once was lost but now am found Was blind but now I see }

\score {
  \new ChoirStaff <<
    \new Staff \with { \consists Merge_rests_engraver } <<
      \global
      \new Voice = "soprano" { \voiceOne \soprano }
      \new Voice = "alto" { \voiceTwo \alto }
    >>
    \new Lyrics \with { ignoreMelismata = ##t } \lyricsto "soprano" \verseA
    \new Staff \with { \consists Merge_rests_engraver } <<
      \global
      \clef bass
      \new Voice = "tenor" { \voiceOne \tenor }
      \new Voice = "bass" { \voiceTwo \bass }
    >>
  >>
  \layout {
    indent = 0
    \context { \Lyrics \override LyricSpace.minimum-distance = #1.0 }
  }
}
