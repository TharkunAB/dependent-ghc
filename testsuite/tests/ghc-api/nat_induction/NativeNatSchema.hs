{-# LANGUAGE DataKinds, GADTs, TypeFamilies, UndecidableInstances #-}
module NativeNatSchema where

data Count = Empty | More Count

data Cells (n :: Count) a where
  None :: Cells 'Empty a
  Layer :: a -> Cells n a -> Cells ('More n) a

type family Append (n :: Count) (m :: Count) :: Count where
  Append 'Empty m = m
  Append ('More n) m = 'More (Append n m)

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
