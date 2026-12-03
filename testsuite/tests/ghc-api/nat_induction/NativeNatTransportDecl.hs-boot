{-# LANGUAGE DataKinds, DependentTypes #-}
module NativeNatTransportDecl (transport, transportCopy, programmatic, wrongStep, nonfinite) where

import GHC.TerminationMode (L)
import NativeNatSchema

transport :: forall (n %L :: Count) a. Cells (Append n 'Empty) a -> Cells n a
transportCopy :: forall (n %L :: Count) a. Cells (Append n 'Empty) a -> Cells (CopyCount n) a
programmatic :: forall (n :: Count) a. Cells (Append n 'Empty) a -> Cells n a
wrongStep :: forall (n %L :: Count) a. Cells (DoubleCount n) a -> Cells n a
nonfinite :: forall (n %L :: Count) a. Cells (StuckCount n) a -> Cells (StuckCopy n) a
