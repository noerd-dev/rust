<script setup lang="ts">
import { useRelationField } from '../../../composables/useRelationField'
import { __ } from '../../../runtime/i18n'
import Button from '../../../components/ui/Button.vue'
import InputError from '../../../components/ui/InputError.vue'
import InputLabel from '../../../components/ui/InputLabel.vue'
import MagnifyingGlass from '../../../components/ui/icons/MagnifyingGlass.vue'
import XMark from '../../../components/ui/icons/XMark.vue'

/** The polymorphic relation field of the compact theme. */
const { state, label, listComponent, selectedRelationType, typeOptions, onInputClick, openPicker, clear } = useRelationField()
</script>

<template>
    <div class="flex items-center gap-2">
        <InputLabel
            :for="state.fieldName"
            :value="label"
            :required="state.required"
            :help-text="state.helpText"
            :title="label"
            class="w-36 shrink-0 truncate pb-0!"
        />
        <div class="min-w-0 flex-1">
            <div class="grid grid-cols-12 gap-2">
                <div class="col-span-4">
                    <select
                        v-model="selectedRelationType"
                        class="focus:ring-brand-border block h-7 w-full appearance-none rounded-sm border border-zinc-200 bg-white py-1 ps-2 pe-2 text-base text-zinc-700 focus:ring-1 focus:outline-none disabled:text-zinc-500 sm:text-sm"
                        :disabled="state.readonly"
                    >
                        <option v-for="option in typeOptions" :key="option.value" :value="option.value">{{ option.label }}</option>
                    </select>
                </div>
                <div class="col-span-8">
                    <div class="flex">
                        <input
                            class="focus:ring-brand-border block h-7 w-full cursor-pointer appearance-none rounded-sm border border-zinc-200 bg-white py-1 ps-2 pe-2 text-base text-zinc-700 placeholder-zinc-400 read-only:text-zinc-500 read-only:placeholder-zinc-400/70 focus:ring-1 focus:outline-none sm:text-sm"
                            type="text"
                            readonly
                            :id="state.fieldName"
                            :value="state.displayTitle"
                            @click="onInputClick"
                        />

                        <button
                            v-if="state.displayTitle && !state.readonly"
                            :aria-label="__('Clear selection')"
                            class="mt-0! ml-1! inline-flex h-7 items-center px-2 text-zinc-400 hover:text-zinc-600"
                            type="button"
                            @click="clear"
                        >
                            <XMark class="h-5 w-5" />
                        </button>

                        <Button
                            v-if="!state.readonly && listComponent"
                            :aria-label="__('Search')"
                            class="mt-0! ml-1! h-7! rounded-sm px-2!"
                            type="button"
                            @click="openPicker"
                        >
                            <MagnifyingGlass />
                        </Button>
                    </div>
                </div>
            </div>
            <InputError :messages="state.errorMessages" class="mt-2" />
        </div>
    </div>
</template>
