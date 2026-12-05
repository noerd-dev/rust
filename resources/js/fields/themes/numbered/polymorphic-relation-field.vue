<script setup lang="ts">
import { useRelationField } from '../../../composables/useRelationField'
import { __ } from '../../../runtime/i18n'
import Button from '../../../components/ui/Button.vue'
import InputError from '../../../components/ui/InputError.vue'
import MagnifyingGlass from '../../../components/ui/icons/MagnifyingGlass.vue'
import XMark from '../../../components/ui/icons/XMark.vue'
import NumberedRow from '../../../components/detail/NumberedRow.vue'

/** The polymorphic relation field of the numbered theme. */
const { state, props, listComponent, selectedRelationType, typeOptions, onInputClick, openPicker, clear } = useRelationField()
</script>

<template>
    <NumberedRow :field="props.numberedRowField" :messages="[]">
        <div class="grid grid-cols-12 gap-2">
            <div class="col-span-4">
                <select
                    v-model="selectedRelationType"
                    class="block h-9 w-full appearance-none rounded-none border border-zinc-400 bg-white py-1.5 ps-2 pe-2 text-base text-zinc-700 focus:border-dotted focus:border-zinc-600 focus:ring-0 focus:outline-none disabled:text-zinc-500 sm:text-sm"
                    :disabled="state.readonly"
                >
                    <option v-for="option in typeOptions" :key="option.value" :value="option.value">{{ option.label }}</option>
                </select>
            </div>
            <div class="col-span-8">
                <div class="flex">
                    <input
                        class="block h-9 w-full cursor-pointer appearance-none rounded-none border border-zinc-400 bg-white py-1.5 ps-2 pe-2 text-base text-zinc-700 placeholder-zinc-400 read-only:text-zinc-500 read-only:placeholder-zinc-400/70 focus:border-dotted focus:border-zinc-600 focus:ring-0 focus:outline-none sm:text-sm"
                        type="text"
                        readonly
                        :id="state.fieldName"
                        :value="state.displayTitle"
                        @click="onInputClick"
                    />

                    <button
                        v-if="state.displayTitle && !state.readonly"
                        :aria-label="__('Clear selection')"
                        class="mt-0! ml-1! inline-flex h-9 items-center px-2 text-zinc-400 hover:text-zinc-600"
                        type="button"
                        @click="clear"
                    >
                        <XMark class="h-5 w-5" />
                    </button>

                    <Button
                        v-if="!state.readonly && listComponent"
                        :aria-label="__('Search')"
                        class="mt-0! ml-1! h-9! rounded-none px-2!"
                        type="button"
                        @click="openPicker"
                    >
                        <MagnifyingGlass />
                    </Button>
                </div>
            </div>
        </div>
        <InputError :messages="state.errorMessages" class="mt-2" />
    </NumberedRow>
</template>
