{-# LANGUAGE DataKinds, GADTs, TypeFamilies, UndecidableInstances #-}
module NativeNatSchema where

import Data.Kind (Type)
import GHC.TypeNats (Nat)
import qualified GHC.TypeNats.Experimental as N

data Count = Empty | More Count

data Cells (n :: Count) a where
  None :: Cells 'Empty a
  Layer :: a -> Cells n a -> Cells ('More n) a

data Elements a (n :: Count) where
  NoElements :: Elements a 'Empty
  Element :: a -> Elements a n -> Elements a ('More n)

type family Append (n :: Count) (m :: Count) :: Count where
  Append 'Empty m = m
  Append ('More n) m = 'More (Append n m)

type family FromCount (n :: Nat) :: Count where
  FromCount 0 = 'Empty

type instance N.FromNatural Count n = FromCount n

type family FromNatural (target :: Type) (n :: Nat) :: target
type instance FromNatural Count 0 = 'Empty

data OtherCount = OtherEmpty | OtherMore OtherCount

data OtherCells (n :: OtherCount) a where
  NoOtherCells :: OtherCells 'OtherEmpty a
  OtherLayer :: a -> OtherCells n a -> OtherCells ('OtherMore n) a

type family AppendOther (n :: OtherCount) (m :: OtherCount) :: OtherCount where
  AppendOther 'OtherEmpty m = m
  AppendOther ('OtherMore n) m = 'OtherMore (AppendOther n m)

-- Both equations are compatible. The native checker requires one match.
type instance N.FromNatural OtherCount n = 'OtherEmpty
type instance N.FromNatural OtherCount 0 = 'OtherEmpty

type family CopyCount (n :: Count) :: Count where
  CopyCount 'Empty = 'Empty
  CopyCount ('More n) = 'More (CopyCount n)

type family DoubleCount (n :: Count) :: Count where
  DoubleCount 'Empty = 'Empty
  DoubleCount ('More n) = 'More ('More (DoubleCount n))

type family StuckCount (n :: Count) :: Count where
  StuckCount 'Empty = StuckCount 'Empty
  StuckCount ('More n) = 'More (StuckCount n)

type family StuckCopy (n :: Count) :: Count where
  StuckCopy 'Empty = StuckCount 'Empty
  StuckCopy ('More n) = 'More (StuckCopy n)
