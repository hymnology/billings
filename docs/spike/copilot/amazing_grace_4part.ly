\version "2.18.2" % specify the version of LilyPond

\header {
  title = "Amazing Grace"
  composer = "John Newton"
  poet = "John Newton"
}

soprano = \relative c'' {
  \partial 4
  d4 | g2 g4 | a2 g4 | b2 a4 | g2. |
  d4 | g2 g4 | a2 g4 | b2 a4 | g2. |
  b4 | d2 b4 | a2 g4 | a2 b4 | g2. |
  d4 | g2 g4 | a2 g4 | b2 a4 | g2.
}

alto = \relative c' {
  \partial 4
  b4 | d2 d4 | e2 d4 | g2 f4 | e2. |
  b4 | d2 d4 | e2 d4 | g2 f4 | e2. |
  g4 | b2 g4 | f2 e4 | f2 g4 | e2. |
  b4 | d2 d4 | e2 d4 | g2 f4 | e2.
}

tenor = \relative c {
  \partial 4
  g4 | b2 b4 | d2 b4 | g2 f4 | e2. |
  g4 | b2 b4 | d2 b4 | g2 f4 | e2. |
  d4 | g2 d4 | b2 g4 | a2 b4 | g2. |
  g4 | b2 b4 | d2 b4 | g2 f4 | e2.
}

bass = \relative c {
  \partial 4
  g4 | g2 b4 | d2 b4 | g2 d4 | b2. |
  g4 | g2 b4 | d2 b4 | g2 d4 | b2. |
  d4 | g2 d4 | b2 g4 | a2 b4 | g2. |
  g4 | g2 b4 | d2 b4 | g2 d4 | b2.
}

verseOne = \lyricmode {
  A -- ma -- zing grace! how sweet the sound,
  That saved a wretch like me!
  I once was lost, but now am found,
  Was blind, but now I see.
}

\score {
  \new StaffGroup <<
    \new Staff = "soprano" <<
      \clef treble
      \key G \major
      \time 3/4
      \soprano
    >>
    \new Staff = "alto" <<
      \clef treble
      \key G \major
      \time 3/4
      \alto
    >>
    \new Staff = "tenor" <<
      \clef bass
      \key G \major
      \time 3/4
      \tenor
    >>
    \new Staff = "bass" <<
      \clef bass
      \key G \major
      \time 3/4
      \bass
    >>
    \new Lyrics \lyricsto soprano {
      \verseOne
    }
  >>
  \layout { }
  \midi { }
}