\version "2.24.0"
#(set-default-paper-size "a4")
#(set-global-staff-size 16)

\header {
  title = "Amazing Grace"
  poet = "John Newton (1725–1807)"
  composer = "Carl G. Gläser (1784–1829)"
  arranger = "arr. Lowell Mason (1792–1872)"
  meter = "AZMON  CM"
  tagline = ##f
}

global = {
  \key ees \major
  \time 4/4
  \set Score.autoBeaming = ##f
  \set Score.forbidBreakBetweenBarLines = ##f
  \override Score.NonMusicalPaperColumn.line-break-permission = ##f
}

soprano = {
    bes'4 g'4 f'4 ees'4 g'4 bes'4 aes'4 g'2
    f'4 g'4 aes'4 f'4 f'4 ees'2 \break
    g'4 bes'4 bes'4 aes'4 g'4 f'4 g'4 ees'2
    f'4 g'4 f'4 bes'4 bes4 ees'2
    \bar "|."
}

alto = {
    bes4 bes4 bes4 bes4 bes4 bes4 c'4 bes2
    bes4 bes4 c'4 d'4 d'4 bes2
    bes4 bes4 ees'4 ees'4 ees'4 d'4 ees'4 bes2
    bes4 bes4 bes4 bes4 d'4 ees'2
    \bar "|."
}

tenor = {
    g4 ees4 f4 g4 bes4 g4 f4 ees2
    bes4 bes4 aes4 aes4 bes4 g2
    ees4 g4 g4 f4 ees4 bes4 bes4 g2
    f4 ees4 f4 bes4 bes4 g2
    \bar "|."
}

bass = {
    ees4 bes,4 bes,4 ees,4 ees4 bes,4 f,4 bes,2
    bes,4 ees,4 f,4 bes,4 bes,4 ees,2
    ees4 ees4 bes,4 f,4 g,4 bes,4 ees,4 bes,2
    bes,4 bes,4 bes,4 f,4 bes,4 ees,2
    \bar "|."
}

verseA = \lyricmode { A -- maz -- ing grace how sweet the sound That saved a wretch like me I once was lost but now am found Was blind but now I see }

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
