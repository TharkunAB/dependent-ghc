.. _gacodts:

Generalised algebraic codata types
----------------------------------

.. extension:: GAcoDTs
    :shortdesc: Allow codata observations and copattern equations.

    Accept codata declarations and equations that define a producer by its
    observations.

Declare a codata type with lowercase observation signatures in a ``data``
declaration. The first parameter of each observation is the fully applied
codata type. An observation can return a value of the same codata type with
different indices.

.. code-block:: haskell

    {-# LANGUAGE GAcoDTs #-}

    data Stream a where
      hd :: Stream a -> a
      tl :: Stream a -> Stream a

    repeatS :: a -> Stream a
    hd (repeatS x) = x
    tl (repeatS x) = repeatS x

The two equations define ``repeatS``. Each defines what one observer returns
when applied to the result of ``repeatS``. Use an observer as an ordinary
function. For example, ``hd (tl (repeatS 42))`` returns ``42``.

Each observation forces the receiver and evaluates its own result as needed.
It leaves the other observation results unevaluated, including under
:extension:`StrictData`. Evaluating ``repeatS x`` to weak head normal form
does not evaluate ``x`` or either observation body.
The codata type and each observation result must have lifted types.

Define the producer and its observations in the same declaration group.
Write one unguarded equation per observation and use the same number of
producer arguments in each equation. Argument patterns may be variables or
wildcards. With :extension:`Strict`, the
selected equation follows the usual strict argument rules. Mark a variable
pattern with ``~`` to keep that argument lazy.

A producer with no arguments must have a signature that names the codata
type in this declaration group. For example, write ``ones :: Stream Int``,
``hd ones = 1`` and ``tl ones = ones``. In these equations, use the producer
name without parentheses.

An observation block can include one named constructor. Give it one plain
field for each observation, in observation order, and return the codata type
at its declared parameters. Use the same type syntax in each constructor
field and its observation result. For example, put
``Cons :: a -> Stream a -> Stream a`` alongside ``hd`` and ``tl`` above.
An explicitly named constructor can be exported and matched like an ordinary
data constructor. Its fields remain lazy and do not provide structural
decreases. A refined observation block uses a private constructor.

Put the receiver first in each observation
signature and use implicit outer quantification. The receiver lists the
declared codata parameters in order. With :extension:`GADTs` or
:extension:`TypeFamilies`, one parameter can be replaced by a promoted
constructor applied to distinct type variables.
For example, ``peek :: Prefix ('Succ n) a -> a`` is available only at successor
indices. Each producer still provides a clause for every observation.
Bind new type or kind variables that occur only in the result with a
``forall`` inside that result.
Ordinary clients can use an exported observer without enabling
:extension:`GAcoDTs`.

GHC checks codata for strict positivity. It does not use projections from
codata as structural decreases and does not treat a codata value as a finite
logical result. Copattern syntax alone gives no productivity proof. The
totality checker can certify recursion that decreases on inductive inputs.
With :extension:`SizedTypes` it can also check sized corecursion.

For example, ``delay`` gives the tail equation a size ``j`` smaller than
the current size ``i``. The ``TOTAL`` pragma requires GHC to verify the
producer. It accepts the recursive call at ``j``::

    {-# LANGUAGE DependentTypes, GAcoDTs, SizedTypes #-}
    import GHC.Size

    data SizedStream (s :: ExtSize) a where
      shead :: SizedStream s a -> a
      stail :: SizedStream s a -> Delayed s (\j -> SizedStream (Fin j) a)

    {-# TOTAL repeatS #-}
    repeatS :: forall (i :: Size) a. a -> SizedStream (Fin i) a
    shead (repeatS x) = x
    stail (repeatS x) = delay @(Fin i) (\ @j -> repeatS @j x)

The tail equation ``stail (repeatS x) = stail (repeatS @i x)`` calls the
producer at the same size, so the check fails.

The observation equations follow Agda coinductive records. See also
`Dualizing Generalized Algebraic Data Types by Matrix Transposition
<https://doi.org/10.1007/978-3-319-89884-1_3>`_.
