{-# LANGUAGE DataKinds, GADTs, TypeFamilies #-}
module Sample.Rows (Length(..), Row(..), Join) where

data Length = Start | Next Length

data Row (n :: Length) a where
  End :: Row 'Start a
  Cell :: a -> Row n a -> Row ('Next n) a

type family Join (n :: Length) (m :: Length) :: Length where
  Join 'Start m = m
  Join ('Next n) m = 'Next (Join n m)
